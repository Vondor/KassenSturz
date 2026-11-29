// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the AI settings screens do (M5.7, D-202 to D-205), apart from Qt.
//!
//! The provider (address, model, how its key is kept) and the consent live
//! in the `[AI]` group of this computer's settings file, never in a book
//! (D-168), and are written under the key names `kassensturz-ai` reads
//! (`ProviderSettings::entries`, `ConsentRecord::entries`). The provider's
//! key is only ever in `kassensturz-ai`'s `ProviderKeys`: typed into the
//! screen, handed over once and never read back to it (D-169, threat T-25).
//! This module is compiled only in a build with AI (D-039).

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use kassensturz_ai::{
    AiClient, AiConfig, AiError, ConfigFile, ConsentRecord, FunctionCalling, KeyUse,
    MIN_CONTEXT_TOKENS, ModelInfo, Network, Place, ProviderAddress, ProviderKeys, ProviderSettings,
    SCRIPTED_MODEL, STATEMENT, confirmed, consent_missing, probe_functions, probe_request_body,
};
use kassensturz_ai_chat::{BuildInfo, DEMO_ENV, DemoModel, demo_provider, sample_request};
use kassensturz_core::{Date, ai_switch};
use kassensturz_platform::{APP_ID, Secret, SecretStorage};

use crate::settings::Settings;

/// The question the example request in the consent screen asks. It is
/// English like the rest of what the model gets (D-189) and holds nothing
/// of the user's.
pub const SAMPLE_QUESTION: &str = "How much did I spend on food last month?";

/// The provider's keys of this run of KassenSturz, shared by these screens
/// and the chat (M5.8), so a key remembered until the app closes is the
/// same key in both.
static KEYS: Mutex<Option<(SecretStorage, ProviderKeys)>> = Mutex::new(None);

/// Runs `f` with the provider keys, saved in the place the Password storage
/// setting names now (D-163, D-169): a change of that setting takes effect
/// here at once, keeping what is remembered in memory.
pub fn with_keys<R>(f: impl FnOnce(&mut ProviderKeys) -> R) -> R {
    with_keys_in(Settings::user().pin_storage(), f)
}

/// Runs `f` with `own` keys, or with those of this run when `None`.
fn seals_in<R>(
    own: Option<&Arc<Mutex<ProviderKeys>>>,
    f: impl FnOnce(&mut ProviderKeys) -> R,
) -> R {
    match own {
        Some(keys) => f(&mut keys.lock().unwrap_or_else(|poisoned| poisoned.into_inner())),
        None => with_keys(f),
    }
}

fn with_keys_in<R>(storage: SecretStorage, f: impl FnOnce(&mut ProviderKeys) -> R) -> R {
    let mut held = KEYS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match held.as_mut() {
        Some((place, keys)) => {
            if *place != storage {
                keys.use_stores(storage.keychain(APP_ID), storage.consent_keychain(APP_ID));
                *place = storage;
            }
        }
        None => {
            *held = Some((
                storage,
                ProviderKeys::with_consent_store(
                    storage.keychain(APP_ID),
                    storage.consent_keychain(APP_ID),
                ),
            ));
        }
    }
    let (_, keys) = held.as_mut().expect("set above");
    f(keys)
}

/// Whether the fake model (`KASSENSTURZ_FAKE_AI`, D-193) is switched on:
/// then nothing is sent anywhere, and "Test connection" answers from the
/// app itself (D-205).
pub fn fake_model() -> bool {
    demo_model().is_some()
}

/// The fake model `KASSENSTURZ_FAKE_AI` asks for, if it is switched on.
pub fn demo_model() -> Option<DemoModel> {
    std::env::var(DEMO_ENV)
        .ok()
        .and_then(|value| DemoModel::from_env_value(&value))
}

/// The consent as the screen shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Consent {
    /// The provider is on this computer, or there is none yet: nothing
    /// leaves the machine, so nothing to agree to (D-175).
    NotNeeded,
    /// The user agreed to what is sent to this provider, on this day.
    Given(Date),
    /// The provider is on another computer and the user hasn't agreed yet
    /// to this address and the current statement.
    Missing,
}

/// What the settings form shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    /// The address as saved, or empty.
    pub address: String,
    /// The model as saved, or empty.
    pub model: String,
    /// How the key is kept.
    pub key_use: KeyUse,
    /// Where the address points, if it is usable.
    pub place: Option<Place>,
    /// Which network the address is on, if it is usable (D-746).
    pub network: Option<Network>,
    /// Whether the user allowed plain `http://` to another computer
    /// (D-746).
    pub allow_unencrypted: bool,
    /// Whether the saved address sends unencrypted to another computer.
    pub unencrypted: bool,
    /// Why the saved address can't be used, if it is odd.
    pub address_error: Option<AiError>,
    /// The consent for the saved provider.
    pub consent: Consent,
    /// A given consent whose seal is only in memory (nowhere to save
    /// secrets, or the keychain refused it): it counts until KassenSturz
    /// closes, and the screen says so (B-324).
    pub consent_until_close: bool,
    /// Whether the user chose not to be shown each request for this provider
    /// before it goes, and the consent for it still holds (D-935, D-936).
    pub review_off: bool,
    /// The day of a consent the settings file holds for this address that
    /// KassenSturz can't confirm, because no seal matches it: kept only
    /// until KassenSturz closed last time, or not given in KassenSturz
    /// (B-252). The screen says why it asks again (B-324).
    pub consent_unconfirmed: Option<Date>,
    /// Whether the consent in the file can't be confirmed because the
    /// keychain that keeps its seal can't be read now (#1490), as opposed to
    /// a seal that is missing or doesn't match.
    pub consent_keychain_unreadable: bool,
    /// What the last test found out about the saved model, if it was made
    /// for this address and model.
    pub capability: Option<Capability>,
}

/// What "Test connection" found out about a model, as it is kept on this
/// computer with the provider's settings (D-294, D-320), never in a book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capability {
    /// Whether the model called the test function; `None` when the test
    /// could not tell (not asked, or the request failed).
    pub functions: Option<bool>,
    /// The context size in tokens, when the provider's list said it.
    pub context_tokens: Option<u64>,
}

impl Capability {
    /// Whether the context is smaller than KassenSturz's chat needs.
    pub fn context_small(&self) -> bool {
        self.context_tokens
            .is_some_and(|tokens| tokens < MIN_CONTEXT_TOKENS)
    }
}

/// Whether the test could ask the model to call a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Functions {
    /// It called the test function.
    Yes,
    /// It did not, or its provider refused a request that offers functions.
    No,
    /// Not asked: no model is chosen yet.
    NoModel,
    /// Not asked: the provider is on another computer and the user has not
    /// agreed yet, and nothing is sent to it before (D-035).
    NoConsent,
    /// The request failed; the models were still listed.
    Failed(AiError),
}

/// What a successful "Test connection" found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The models the provider offers.
    pub models: Vec<String>,
    /// The saved model's context size, when the list says it.
    pub context_tokens: Option<u64>,
    /// Whether the saved model called the test function.
    pub functions: Functions,
}

impl Found {
    fn capability(&self) -> Capability {
        Capability {
            functions: match self.functions {
                Functions::Yes => Some(true),
                Functions::No => Some(false),
                _ => None,
            },
            context_tokens: self.context_tokens,
        }
    }
}

/// The settings keys of the kept test result (D-320): which address and
/// model it is for, and what it found. Written by the settings page only,
/// in the `[AI]` group next to the provider's keys.
const CAPABILITY_FOR_KEY: &str = "CapabilityFor";
const CAPABILITY_FUNCTIONS_KEY: &str = "CapabilityFunctions";
const CAPABILITY_CONTEXT_KEY: &str = "CapabilityContext";

/// Whether the test may ask the model to call a function, and what came of
/// it. `ask` is only run when a model is chosen and, for a provider on
/// another computer, the user has agreed (`consent_missing` false): nothing
/// is sent before (D-035).
fn ask_functions(
    has_model: bool,
    consent_missing: bool,
    ask: impl FnOnce() -> Result<FunctionCalling, AiError>,
) -> Functions {
    if !has_model {
        return Functions::NoModel;
    }
    if consent_missing {
        return Functions::NoConsent;
    }
    match ask() {
        Ok(FunctionCalling::Yes) => Functions::Yes,
        Ok(FunctionCalling::No) => Functions::No,
        Err(AiError::NoConsent) => Functions::NoConsent,
        Err(error) => Functions::Failed(error),
    }
}

/// The model's entry in a list, also when the provider writes it with the
/// `models/` prefix of Gemini's list (D-209).
fn find_model<'a>(infos: &'a [ModelInfo], model: &str) -> Option<&'a ModelInfo> {
    infos
        .iter()
        .find(|info| info.id == model || info.id.strip_prefix("models/") == Some(model))
}

/// What saving the form did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    /// The settings as typed can't be used. `unencrypted_off` is whether
    /// the user unticked "Allow unencrypted connections" for an `http://`
    /// address while it was saved as allowed: then only that choice was
    /// written, so plain `http://` to another computer stops at once and
    /// the box shows what is in force (R2-4, D-746). Otherwise nothing was
    /// written.
    Refused {
        /// Why the settings as typed can't be used.
        error: AiError,
        /// Whether the saved opt-in to plain `http://` was turned off.
        unencrypted_off: bool,
    },
    /// The settings file couldn't be written; the old settings stay.
    NotWritten,
    /// Written. `key_error` is why a key couldn't be kept or an old one
    /// couldn't be removed, which doesn't undo the settings.
    Written {
        /// Where the provider is.
        place: Place,
        /// Whether the user has to agree before anything is sent.
        consent_needed: bool,
        /// A problem with the key, if any.
        key_error: Option<AiError>,
    },
}

/// What an address as typed is, for the hint under the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checked {
    /// Where the provider is.
    pub place: Place,
    /// Which network it is on (D-746).
    pub network: Network,
    /// Whether what is sent to it would travel unencrypted to another
    /// computer.
    pub unencrypted: bool,
}

/// The AI settings of a settings file: written through KConfig, read the
/// way `kassensturz-ai` reads them.
pub struct Store {
    settings: Settings,
    config: ConfigFile,
    /// Where the consent seals live (B-252): `None` for the provider keys
    /// of this run ([`with_keys`]), else keys of the store's own (tests).
    keys: Option<Arc<Mutex<ProviderKeys>>>,
    /// Where copies made before a settings format change go: `None` for next to the file,
    /// else this folder (B-435, see [`backup_folder`]).
    backup_folder: Option<PathBuf>,
    /// A key whose writes fail, so a test can reach the paths of a settings
    /// file that can't be written.
    #[cfg(test)]
    refused_key: Mutex<String>,
}

/// What is added to the settings file's name for its copy made before the
/// look at a request can be turned off for a provider (D-936).
pub const SETTINGS_BACKUP_SUFFIX: &str = ".before-request-review-off";

/// First deletion of a shipped shortcut extends its old show/hide setting.
pub(crate) const CHAT_BUTTON_BACKUP_SUFFIX: &str = ".before-chat-button-deletion";

/// Where the Store app puts settings backups: KassenSturz's own folder,
/// `Documents\KassenSturz`, where its other backups are too (D-856).
/// Windows keeps a file that a packaged app creates in `%LOCALAPPDATA%` in
/// the package's `LocalCache`, so a copy made "next to" a settings file that
/// was there before the Store app landed somewhere else, where nobody finds
/// it, and an uninstall deletes it (B-435). `None` everywhere else and in
/// the test profile: there the copy goes next to the file.
fn backup_folder() -> Option<PathBuf> {
    if crate::test_profile::data_folder().is_some() || !crate::platform::in_app_package() {
        return None;
    }
    crate::platform::app_folder()
}

// Publish only a complete copy, and keep the first one if two app windows
// race to make it. An interrupted copy never appears under the backup name.
fn copy_settings_once(from: &Path, to: &Path, copy_name: &str) -> bool {
    static NEXT_PART: AtomicUsize = AtomicUsize::new(0);
    let part = to.with_file_name(format!(
        "{copy_name}.{}.{}.part",
        std::process::id(),
        NEXT_PART.fetch_add(1, Ordering::Relaxed),
    ));
    let copied = (|| -> io::Result<()> {
        let mut source = File::open(from)?;
        let mut target = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)?;
        let write = (|| {
            target.set_permissions(source.metadata()?.permissions())?;
            io::copy(&mut source, &mut target)?;
            target.sync_all()
        })();
        drop(target);
        let published = write.and_then(|()| crate::platform::rename_no_replace(&part, to));
        if published.is_err() {
            let _ = fs::remove_file(&part);
        }
        published
    })();
    copied.is_ok() || to.is_file()
}

impl Store {
    /// The settings of this user on this computer.
    pub fn user() -> Self {
        Self {
            settings: Settings::user(),
            config: ConfigFile::user(),
            keys: None,
            backup_folder: backup_folder(),
            #[cfg(test)]
            refused_key: Mutex::new(String::new()),
        }
    }

    /// The settings in the file at `path`.
    #[cfg(test)]
    pub fn at(path: &std::path::Path) -> Self {
        Self {
            settings: Settings::at(path),
            config: ConfigFile::at(path),
            keys: Some(Arc::new(Mutex::new(ProviderKeys::new(None)))),
            backup_folder: None,
            refused_key: Mutex::new(String::new()),
        }
    }

    /// The settings file, read as every AI call reads it.
    pub fn config(&self) -> &ConfigFile {
        &self.config
    }

    /// A client that reads the settings at every call, and counts a
    /// consent only with the seal KassenSturz's consent screen made for it
    /// (B-252).
    ///
    /// With an AI provider plugin chosen as the kind of service (D-928),
    /// the client translates through it; the plugin is loaded here, and
    /// only while AI is on (D-013).
    pub fn client(&self) -> AiClient {
        let keys = self.keys.clone();
        let client = AiClient::new(self.config.clone()).with_consent_seal(move |address| {
            seals_in(keys.as_ref(), |keys| keys.sealed_consent(address))
        });
        match crate::ai_provider_plugins::chosen(&self.settings) {
            Some(id) if self.config.read().enabled() => {
                let folder = crate::plugins::folder();
                client.with_translator(crate::ai_provider_plugins::translator(
                    folder.as_deref(),
                    &id,
                ))
            }
            _ => client,
        }
    }

    /// Runs `f` with the keys that hold the consent seals.
    fn with_seals<R>(&self, f: impl FnOnce(&mut ProviderKeys) -> R) -> R {
        seals_in(self.keys.as_ref(), f)
    }

    /// The consent in the settings file for `address`, if KassenSturz's
    /// consent screen sealed it (B-252); a consent without the seal is no
    /// consent.
    fn consent_for(&self, config: &AiConfig, address: &ProviderAddress) -> Option<ConsentRecord> {
        let sealed = self.with_seals(|keys| keys.sealed_consent(address));
        confirmed(config.consent(), sealed.as_ref()).cloned()
    }

    fn text(&self, key: &str) -> String {
        self.settings.text(ai_switch::GROUP, key)
    }

    pub(crate) fn put(&self, key: &str, value: &str) -> bool {
        #[cfg(test)]
        if *self.refused_key.lock().unwrap() == key {
            return false;
        }
        self.settings.set_text(ai_switch::GROUP, key, value)
    }

    /// What the form shows now.
    pub fn form(&self) -> Form {
        let address = self.text(kassensturz_ai::ADDRESS_KEY);
        let model = self.text(kassensturz_ai::MODEL_KEY);
        let key_use = KeyUse::from_word(&self.text(kassensturz_ai::KEY_USE_KEY));
        let allow_unencrypted =
            kassensturz_ai::allowed(&self.text(kassensturz_ai::ALLOW_UNENCRYPTED_KEY));
        let parsed = ProviderAddress::parse_with(&address, allow_unencrypted);
        let config = self.config.read();
        let mut consent_keychain_unreadable = false;
        let (consent, consent_until_close, consent_unconfirmed) = match &parsed {
            Ok(parsed) if parsed.place() == Place::AnotherComputer => {
                match self.consent_for(&config, parsed) {
                    Some(consent) if consent.covers(parsed) => (
                        Consent::Given(consent.day),
                        !self.with_seals(|keys| keys.consent_seal_saved(&consent)),
                        None,
                    ),
                    _ => {
                        let unconfirmed = config
                            .consent()
                            .filter(|file| file.covers(parsed))
                            .map(|file| file.day);
                        consent_keychain_unreadable = unconfirmed.is_some()
                            && self.with_seals(|keys| keys.consent_seal_unreadable(parsed));
                        (Consent::Missing, false, unconfirmed)
                    }
                }
            }
            _ => (Consent::NotNeeded, false, None),
        };
        let review_off = matches!(consent, Consent::Given(_)) && self.review_skipped();
        let usable = parsed.as_ref().ok();
        let place = usable.map(ProviderAddress::place);
        let network = usable.map(ProviderAddress::network);
        let unencrypted = usable.is_some_and(ProviderAddress::is_unencrypted_to_another_computer);
        let address_error = match parsed {
            Err(error) if !address.trim().is_empty() => Some(error),
            _ => None,
        };
        let capability = self.kept_capability(&address, &model);
        Form {
            capability,
            place,
            network,
            allow_unencrypted,
            unencrypted,
            address,
            model,
            key_use,
            address_error,
            consent,
            consent_until_close,
            review_off,
            consent_unconfirmed,
            consent_keychain_unreadable,
        }
    }

    fn capability_target(address: &str, model: &str) -> String {
        format!("{address}|{model}")
    }

    /// What the last test found, if it was made for this address and model.
    fn kept_capability(&self, address: &str, model: &str) -> Option<Capability> {
        if model.is_empty()
            || self.text(CAPABILITY_FOR_KEY) != Self::capability_target(address, model)
        {
            return None;
        }
        let capability = Capability {
            functions: match self.text(CAPABILITY_FUNCTIONS_KEY).as_str() {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            },
            context_tokens: self
                .text(CAPABILITY_CONTEXT_KEY)
                .parse()
                .ok()
                .filter(|tokens| *tokens > 0),
        };
        (capability != Capability::default()).then_some(capability)
    }

    /// Keeps what a test found for the saved address and model, replacing
    /// the earlier result. Best effort: the test's answer is shown either
    /// way.
    fn keep_capability(&self, address: &str, model: &str, capability: Capability) {
        let functions = match capability.functions {
            Some(true) => "yes",
            Some(false) => "no",
            None => "",
        };
        let context = capability
            .context_tokens
            .map(|tokens| tokens.to_string())
            .unwrap_or_default();
        let _ = self.put(CAPABILITY_FOR_KEY, &Self::capability_target(address, model))
            && self.put(CAPABILITY_FUNCTIONS_KEY, functions)
            && self.put(CAPABILITY_CONTEXT_KEY, &context);
    }

    /// Whether the last connection test of the saved address and model
    /// found that the model does not call functions (D-324). False when
    /// there is no result, or it says yes or does not know.
    pub fn test_found_no_functions(&self) -> bool {
        self.form()
            .capability
            .is_some_and(|capability| capability.functions == Some(false))
    }

    /// The exact request the function test sends to the saved model, for
    /// the screen to show before it runs (D-204). Nothing is sent. Empty
    /// while no model is saved.
    pub fn capability_request(&self) -> String {
        let model = self.text(kassensturz_ai::MODEL_KEY);
        if model.is_empty() {
            String::new()
        } else {
            // The answer limit goes only to a server on this computer
            // (D-595).
            let place = self
                .config
                .read()
                .connection()
                .map_or(Place::AnotherComputer, |provider| provider.address.place());
            probe_request_body(&model, place)
        }
    }

    /// Checks an address as typed, for the hint under the field, with the
    /// user's choice whether plain `http://` to another computer is allowed
    /// (D-746).
    pub fn check_address(address: &str, allow_unencrypted: bool) -> Result<Checked, AiError> {
        ProviderAddress::parse_with(address, allow_unencrypted).map(|address| Checked {
            place: address.place(),
            network: address.network(),
            unencrypted: address.is_unencrypted_to_another_computer(),
        })
    }

    /// Saves the provider as typed. A `key` typed with it is kept as
    /// `key_use` says; a key kept for an earlier address or in an earlier
    /// way is removed first (D-203), so a changed address never has the old
    /// server's key left behind. Plain `http://` to another computer is
    /// refused; the screen saves through [`Store::save_with`].
    #[cfg(test)]
    pub fn save(
        &self,
        keys: &mut ProviderKeys,
        address: &str,
        model: &str,
        key_use: KeyUse,
        key: Option<Secret>,
    ) -> Saved {
        self.save_with(keys, address, model, key_use, false, key)
    }

    /// Like [`Store::save`], with the user's choice whether plain `http://`
    /// to another computer is allowed (D-746), which is saved with it.
    pub fn save_with(
        &self,
        keys: &mut ProviderKeys,
        address: &str,
        model: &str,
        key_use: KeyUse,
        allow_unencrypted: bool,
        key: Option<Secret>,
    ) -> Saved {
        let provider =
            match ProviderSettings::with_options(address, model, key_use, allow_unencrypted) {
                Ok(provider) => provider,
                Err(error) => return self.refused(error, address, allow_unencrypted),
            };
        // The skip belongs to one address: another one is asked about again,
        // also when the old address is typed back later (D-936). Done first,
        // so a skip that can't be cleared leaves the provider as it was.
        if self
            .config
            .read()
            .review_off()
            .is_some_and(|off| *off != provider.address)
            && !self.clear_review_off()
        {
            return Saved::NotWritten;
        }
        let earlier = self.config.read().provider().ok().cloned();
        if !provider
            .entries()
            .iter()
            .all(|(name, value)| self.put(name, value))
        {
            return Saved::NotWritten;
        }
        let mut key_error = None;
        if let Some(earlier) = earlier
            && matches!(earlier.key_use, KeyUse::UntilClose | KeyUse::Saved)
            && (earlier.address.origin() != provider.address.origin()
                || earlier.key_use != provider.key_use)
        {
            key_error = keys.forget(&earlier.address).err();
        }
        if let Some(key) = key.filter(|key| !key.is_empty())
            && let Err(error) = keys.keep(&provider.address, provider.key_use, key)
        {
            key_error = Some(error);
        }
        Saved::Written {
            place: provider.address.place(),
            // `keys` are this run's keys, held already: the seal is read
            // from them, never through the lock again.
            consent_needed: consent_missing(
                &provider.address,
                confirmed(
                    self.config.read().consent(),
                    match &self.keys {
                        Some(own) => {
                            seals_in(Some(own), |own| own.sealed_consent(&provider.address))
                        }
                        None => keys.sealed_consent(&provider.address),
                    }
                    .as_ref(),
                ),
            ),
            key_error,
        }
    }

    /// What a refused save does with the box: unticked for an `http://`
    /// address while plain `http://` is saved as allowed, the box wins and
    /// only the opt-in is turned off, since the safe choice must never
    /// depend on the rest of the form being right (R2-4, D-746). The rest
    /// of what was saved stays.
    fn refused(&self, error: AiError, address: &str, allow_unencrypted: bool) -> Saved {
        let typed_http = address
            .trim()
            .get(..7)
            .is_some_and(|start| start.eq_ignore_ascii_case("http://"));
        let saved_allowed =
            kassensturz_ai::allowed(&self.text(kassensturz_ai::ALLOW_UNENCRYPTED_KEY));
        if !typed_http || allow_unencrypted || !saved_allowed {
            return Saved::Refused {
                error,
                unencrypted_off: false,
            };
        }
        if !self.put(
            kassensturz_ai::ALLOW_UNENCRYPTED_KEY,
            kassensturz_ai::allow_word(false),
        ) {
            return Saved::NotWritten;
        }
        Saved::Refused {
            error,
            unencrypted_off: true,
        }
    }

    /// Takes the key saved for the saved provider out of `keys`' place,
    /// before the Password storage moves to another one (M6-B134, D-575):
    /// remembered until KassenSturz closes, never copied. Nothing to do
    /// when no usable provider address is saved, since no key can be filed
    /// without one.
    pub fn remove_saved_key(&self, keys: &mut ProviderKeys) -> Result<(), AiError> {
        match self.config.read().connection() {
            Ok(provider) => keys.remove_saved(&provider.address),
            Err(_) => Ok(()),
        }
    }

    /// Removes the key kept for the saved provider, in memory and where it
    /// was saved. Fails with `ai.no-provider` when none is set up.
    pub fn forget_key(&self, keys: &mut ProviderKeys) -> Result<(), AiError> {
        let config = self.config.read();
        keys.forget(&config.connection()?.address)
    }

    /// Records that the user agreed to what is sent to the saved provider,
    /// on `today`, to the current statement. Returns whether it was
    /// written; nothing is recorded for a provider that isn't usable.
    /// The app itself calls [`Self::give_consent_noting`]; this short form
    /// is kept for the tests.
    #[cfg(test)]
    pub fn give_consent(&self, today: Date) -> bool {
        self.give_consent_noting(today).0
    }

    /// [`Store::give_consent`], and why its seal couldn't be saved where
    /// secrets go, if it couldn't: then the consent counts only until
    /// KassenSturz closes (B-259, B-324), and the developer mode's log
    /// says why.
    pub fn give_consent_noting(&self, today: Date) -> (bool, Option<AiError>) {
        let config = self.config.read();
        // The consent is for the server, so it can be given before a model
        // is chosen: listing a remote provider's models needs it first
        // (B-398, #1200).
        let Ok(provider) = config.connection() else {
            return (false, None);
        };
        let record = ConsentRecord::give(&provider.address, today);
        // A new agreement is a new decision: the provider's requests are
        // shown again until the user chooses otherwise (D-936).
        if !self.clear_review_off() {
            return (false, None);
        }
        // The seal first: a consent in the file without it counts for
        // nothing. The seal always holds in memory until KassenSturz
        // closes; a keychain that refuses to save it (B-259) only means
        // the user is asked again at the next start, so it doesn't stop
        // the consent the user just gave.
        let sealed = self.with_seals(|keys| keys.seal_consent(&record));
        let written = record
            .entries()
            .iter()
            .all(|(name, value)| self.put(name, value));
        (written, sealed.err())
    }

    /// Takes the consent back: nothing goes to a provider on another
    /// computer until the user agrees again. Returns whether it was
    /// written.
    pub fn withdraw_consent(&self) -> bool {
        if let Ok(provider) = self.config.read().connection() {
            // Even if this fails, the emptied file below holds no consent.
            let _ = self.with_seals(|keys| keys.unseal_consent(&provider.address));
        }
        // Without the agreement the look at each request comes back (D-936).
        let cleared = self.clear_review_off();
        [
            kassensturz_ai::CONSENT_ADDRESS_KEY,
            kassensturz_ai::CONSENT_STATEMENT_KEY,
            kassensturz_ai::CONSENT_DAY_KEY,
        ]
        .iter()
        .all(|name| self.put(name, ""))
            && cleared
    }

    /// Whether the saved provider's requests go without being shown first
    /// (D-935, D-936): the user chose so for this address, and the consent
    /// for the same address still holds, with its seal and the current
    /// statement. Without the key, with another address or without the
    /// consent every request is shown.
    pub fn review_skipped(&self) -> bool {
        let config = self.config.read();
        let (Some(off), Ok(provider)) = (config.review_off(), config.provider()) else {
            return false;
        };
        *off == provider.address
            && self
                .consent_for(&config, &provider.address)
                .is_some_and(|consent| consent.covers(&provider.address))
    }

    /// Chooses whether the saved provider's requests are shown first. Turning
    /// it on is refused (`false`) for a provider on this computer, without a
    /// consent that holds, and when the settings file can't be copied first:
    /// the file gets a copy of itself next to it, once, before this key is
    /// first written (D-936). Turning it off removes the key.
    pub fn set_review_off(&self, off: bool) -> bool {
        if !off {
            return self.clear_review_off();
        }
        let config = self.config.read();
        let Ok(provider) = config.provider() else {
            return false;
        };
        let address = &provider.address;
        if address.place() != Place::AnotherComputer
            || !self
                .consent_for(&config, address)
                .is_some_and(|consent| consent.covers(address))
        {
            return false;
        }
        self.back_up_settings(SETTINGS_BACKUP_SUFFIX)
            && self.put(kassensturz_ai::REQUEST_REVIEW_OFF_KEY, address.as_str())
    }

    /// Removes a shipped shortcut after backing up the previous settings format.
    pub fn remove_builtin_chat_button(&self, word: &str) -> bool {
        use kassensturz_core::ai_switch::{BuiltinChatButton, DELETED_CHAT_BUTTON};
        let Some(button) = BuiltinChatButton::from_word(word) else {
            return false;
        };
        crate::ai_chat_buttons::has_builtin_button(&self.settings, word)
            && self.back_up_settings(CHAT_BUTTON_BACKUP_SUFFIX)
            && self.put(button.key(), DELETED_CHAT_BUTTON)
    }

    /// Removes the kept address of the skip; nothing is written when there
    /// is none, so a file that never had the key stays as it is.
    fn clear_review_off(&self) -> bool {
        self.text(kassensturz_ai::REQUEST_REVIEW_OFF_KEY).is_empty()
            || self.put(kassensturz_ai::REQUEST_REVIEW_OFF_KEY, "")
    }

    /// Copies the settings file next to itself before a new kind of entry is
    /// first written to it (AGENTS.md §1: a settings change keeps a way
    /// back); in the Store app into KassenSturz's own folder instead
    /// (B-435). The copy is made once and never overwritten, so it holds the
    /// file as it was before; one already next to the file counts too. A
    /// file that doesn't exist yet needs none; where the file is unknown or
    /// can't be copied, nothing is written.
    fn back_up_settings(&self, suffix: &str) -> bool {
        let Some(path) = self.config.path() else {
            return false;
        };
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        let copy_name = format!("{name}{suffix}");
        let beside = path.with_file_name(&copy_name);
        match path.try_exists() {
            Ok(false) => return true,
            Err(_) => return false,
            Ok(true) => {}
        }
        if beside.is_file() {
            return true;
        }
        let Some(folder) = &self.backup_folder else {
            return copy_settings_once(path, &beside, &copy_name);
        };
        let copy = folder.join(&copy_name);
        copy.is_file()
            || (fs::create_dir_all(folder).is_ok() && copy_settings_once(path, &copy, &copy_name))
    }

    /// The key for a test or a question: the one typed for it, else the one
    /// kept for the saved provider, if it needs one.
    pub fn key_for(
        &self,
        keys: &ProviderKeys,
        typed: Option<Secret>,
    ) -> Result<Option<Secret>, AiError> {
        if let Some(key) = typed.filter(|key| !key.is_empty()) {
            return Ok(Some(key));
        }
        let config = self.config.read();
        // The server's settings are enough: the key belongs to the server,
        // and a user who hasn't chosen a model yet still needs it to list
        // the models to choose from (B-403, D-234).
        let provider = config.connection()?;
        keys.get(&provider.address, provider.key_use)
    }

    /// Asks the saved provider for its models, which also shows that the
    /// address and the key work, and then what the saved model can do
    /// (D-294, D-320): its context size where the list says it, and whether
    /// it calls a function (one fixed, made-up test function, nothing from
    /// a book, T-45). The listing sends only the key (D-182); the function
    /// test is a request like any other and needs the agreement of a
    /// provider on another computer first (D-035). With `fake` (the fake
    /// model is on), nothing is sent anywhere and the fake model answers
    /// (D-205). What was found is kept with the provider's settings, for
    /// the address and model it was found for.
    pub fn test_connection(
        &self,
        key: Option<Secret>,
        fake: Option<DemoModel>,
    ) -> Result<Found, AiError> {
        let config = self.config.read();
        if !config.enabled() {
            return Err(AiError::Off);
        }
        let provider = config.connection()?;
        let has_model = !provider.model.is_empty();
        let (infos, functions) = match fake {
            Some(model) => {
                if provider.key_use != KeyUse::None && key.is_none() {
                    return Err(AiError::KeyNeeded);
                }
                let infos = vec![ModelInfo {
                    id: SCRIPTED_MODEL.to_owned(),
                    context_tokens: None,
                }];
                let functions = ask_functions(has_model, false, || {
                    probe_functions(&demo_provider(self.config.clone(), model), None)
                });
                (infos, functions)
            }
            None => {
                let client = self.client();
                let infos = client.list_model_infos(key.as_ref())?;
                let agreed = !consent_missing(
                    &provider.address,
                    self.consent_for(&config, &provider.address).as_ref(),
                );
                let functions = ask_functions(has_model, !agreed, || {
                    probe_functions(&client, key.as_ref())
                });
                (infos, functions)
            }
        };
        let found = Found {
            context_tokens: find_model(&infos, &provider.model)
                .and_then(|info| info.context_tokens),
            models: infos.into_iter().map(|info| info.id).collect(),
            functions,
        };
        if !provider.model.is_empty() {
            self.keep_capability(
                provider.address.as_str(),
                &provider.model,
                found.capability(),
            );
        }
        Ok(found)
    }

    /// An example of the first request of a question to the saved
    /// provider, exactly as the chat builds it, with every `phrase` left
    /// out of it (D-204). Nothing is sent. Also how many places the phrase
    /// was found in.
    pub fn sample(&self, phrase: &str, today: Date) -> Result<(String, usize), AiError> {
        let build = BuildInfo::new(crate::book_session::app_version(), build_commit());
        let client = self.client();
        let mut request = sample_request(&client, &build, today, SAMPLE_QUESTION)?;
        let replaced = request.redact(phrase)?;
        Ok((request.preview().to_owned(), replaced))
    }
}

/// The commit the build is made from, empty when it isn't known.
pub(crate) fn build_commit() -> &'static str {
    option_env!("KASSENSTURZ_BUILD_COMMIT").unwrap_or("")
}

/// The words of what the statement covers, in the order the screen reads
/// them out (D-204).
pub fn statement_words() -> Vec<&'static str> {
    STATEMENT.iter().map(|item| item.as_word()).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kassensturz_ai::{AiError, KeyUse, Place, SCRIPTED_MODEL};
    use kassensturz_core::ai_switch;
    use kassensturz_platform::{Keychain, KeychainError, MemoryKeychain, Secret, SecretKey};

    use super::*;
    use crate::test_folder::TestFolder;

    const TODAY: Date = Date::constant(2026, 10, 25);

    /// A store the test can look into after handing it over.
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

    fn keys() -> (Arc<MemoryKeychain>, ProviderKeys) {
        let memory = Arc::new(MemoryKeychain::new());
        let keys = ProviderKeys::new(Some(Box::new(Shared(memory.clone()))));
        (memory, keys)
    }

    fn secret(text: &str) -> Secret {
        Secret::new(text.to_owned())
    }

    /// A settings file with AI switched on, as the toggle writes it.
    fn on() -> (TestFolder, std::path::PathBuf, Store) {
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let store = Store::at(&file);
        assert!(store.put(ai_switch::ENABLED_KEY, ai_switch::ON));
        (folder, file, store)
    }

    fn written(place: Place, consent_needed: bool) -> Saved {
        Saved::Written {
            place,
            consent_needed,
            key_error: None,
        }
    }

    #[test]
    fn what_is_saved_is_what_kassensturz_ai_reads() {
        let (_folder, file, store) = on();
        let (_, mut keys) = keys();
        assert_eq!(
            store.save(
                &mut keys,
                " http://localhost:11434/v1/ ",
                " qwen3 ",
                KeyUse::None,
                None
            ),
            written(Place::ThisComputer, false)
        );
        // The reader of M5.2 (`AiConfig`) gets the provider the page saved.
        let config = store.config().read();
        let provider = config.provider().expect("a provider");
        assert_eq!(provider.address.as_str(), "http://localhost:11434/v1");
        assert_eq!(provider.model, "qwen3");
        assert_eq!(provider.key_use, KeyUse::None);
        assert!(
            config.enabled(),
            "saving a provider leaves the switch alone"
        );
        let form = store.form();
        assert_eq!(form.address, "http://localhost:11434/v1");
        assert_eq!(form.model, "qwen3");
        assert_eq!(form.place, Some(Place::ThisComputer));
        assert_eq!(form.consent, Consent::NotNeeded);
        assert_eq!(form.address_error, None);
        // As KConfig wrote it, in the group the switch is in.
        let text = std::fs::read_to_string(&file).expect("settings file");
        assert!(text.contains("[AI]"), "{text}");
        assert!(text.contains("ProviderModel=qwen3"), "{text}");
    }

    #[test]
    fn a_refused_provider_writes_nothing() {
        let (_folder, file, store) = on();
        let (_, mut keys) = keys();
        for (address, model, error) in [
            ("http://192.168.1.2:11434/v1", "m", AiError::PlainHttp),
            ("ftp://example.com", "m", AiError::BadAddress),
            ("", "m", AiError::NoProvider),
        ] {
            assert_eq!(
                store.save(&mut keys, address, model, KeyUse::None, None),
                Saved::Refused {
                    error,
                    unencrypted_off: false
                },
                "{address} {model}"
            );
        }
        let text = std::fs::read_to_string(&file).expect("settings file");
        assert!(!text.contains("ProviderAddress"), "{text}");
    }

    /// R2-4: after a refused save, the box the form shows is the choice the
    /// client uses, and whatever the save changed it says it changed.
    #[test]
    fn a_refused_save_never_leaves_the_form_and_the_client_differing_unsaid() {
        let home = "http://192.168.1.2:1234/v1";
        // (address, box ticked, whether the saved opt-in is turned off)
        let cases = [
            (home, false, true),
            (" HTTP://192.168.1.9:1234/v1 ", false, true),
            ("http://", true, false),
            ("ftp://192.168.1.2", false, false),
            ("https://", false, false),
            ("", false, false),
        ];
        for (address, ticked, turned_off) in cases {
            let (_folder, file, store) = on();
            let (_, mut keys) = keys();
            assert!(matches!(
                store.save_with(&mut keys, home, "m", KeyUse::None, true, None),
                Saved::Written { .. }
            ));
            let before = std::fs::read_to_string(&file).expect("settings file");
            let saved = store.save_with(&mut keys, address, "m", KeyUse::None, ticked, None);
            let Saved::Refused {
                unencrypted_off, ..
            } = saved
            else {
                panic!("{address}: {saved:?}");
            };
            assert_eq!(unencrypted_off, turned_off, "{address}");
            let after = std::fs::read_to_string(&file).expect("settings file");
            if !unencrypted_off {
                assert_eq!(after, before, "{address}: unsaid change");
            }
            // The form and the client read the same choice.
            let form = store.form();
            let config = store.config().read();
            let client_allows = config
                .connection()
                .is_ok_and(|provider| provider.allow_unencrypted);
            assert_eq!(form.allow_unencrypted, !turned_off, "{address}");
            assert_eq!(client_allows, !turned_off, "{address}");
            if turned_off {
                // Nothing goes over plain http:// any more.
                assert_eq!(config.connection().err(), Some(AiError::PlainHttp));
                assert_eq!(form.address, home, "the address stays as saved");
                assert_eq!(form.address_error, Some(AiError::PlainHttp));
                assert!(after.contains("AllowUnencrypted=false"), "{after}");
            }
        }
    }

    #[test]
    fn plain_http_elsewhere_is_saved_only_when_allowed() {
        let (_folder, file, store) = on();
        let (_, mut keys) = keys();
        let home = "http://192.168.1.2:1234/v1";
        assert_eq!(Store::check_address(home, false), Err(AiError::PlainHttp));
        assert_eq!(
            Store::check_address(home, true),
            Ok(Checked {
                place: Place::AnotherComputer,
                network: Network::Home,
                unencrypted: true,
            })
        );
        assert_eq!(
            Store::check_address("http://203.0.113.7:1234/v1", true).map(|c| c.network),
            Ok(Network::Internet)
        );
        assert_eq!(
            Store::check_address("http://localhost:1234/v1", false).map(|c| c.unencrypted),
            Ok(false)
        );
        assert_eq!(
            store.save_with(&mut keys, home, "m", KeyUse::None, true, None),
            written(Place::AnotherComputer, true)
        );
        let form = store.form();
        assert!(form.allow_unencrypted && form.unencrypted);
        assert_eq!(form.network, Some(Network::Home));
        assert_eq!(form.consent, Consent::Missing);
        let text = std::fs::read_to_string(&file).expect("settings file");
        assert!(text.contains("AllowUnencrypted=true"), "{text}");
        // The client reads the same choice.
        let config = store.config().read();
        assert!(config.provider().expect("a provider").allow_unencrypted);
    }

    #[test]
    fn an_address_without_a_model_is_saved_and_can_list_models_but_not_chat() {
        let (_folder, _file, store) = on();
        let (_, mut keys) = keys();
        let saved = store.save(&mut keys, "http://127.0.0.1:1/v1", "  ", KeyUse::None, None);
        assert!(matches!(saved, Saved::Written { .. }), "{saved:?}");
        // The test reaches the server (nothing listens on port 1) ...
        assert_eq!(store.test_connection(None, None), Err(AiError::Unreachable));
        // ... but there is no provider to ask a question yet.
        assert_eq!(store.sample("", TODAY), Err(AiError::NoProvider));
    }

    #[test]
    fn the_key_for_listing_models_is_found_before_a_model_is_chosen() {
        // The app looks the key up before it lists the models; an empty
        // model must not stop it there with "no provider" (B-403).
        let (_folder, _file, store) = on();
        let (_, mut keys) = keys();
        store.save(&mut keys, "http://127.0.0.1:1/v1", "", KeyUse::None, None);
        assert_eq!(store.key_for(&keys, None), Ok(None));
        let cloud = "https://api.example.com/v1";
        store.save(
            &mut keys,
            cloud,
            "",
            KeyUse::Saved,
            Some(secret("test-key-ui-list")),
        );
        assert_eq!(
            store.key_for(&keys, None).unwrap(),
            Some(secret("test-key-ui-list"))
        );
        // The whole test, as the app runs it, reaches the server.
        store.save(&mut keys, "http://127.0.0.1:1/v1", "", KeyUse::None, None);
        let result = store
            .key_for(&keys, None)
            .and_then(|key| store.test_connection(key, None));
        assert_eq!(result.err(), Some(AiError::Unreachable));
    }

    #[test]
    fn another_computer_is_asked_again_for_every_new_address() {
        let (_folder, _file, store) = on();
        let (_, mut keys) = keys();
        assert_eq!(
            store.save(
                &mut keys,
                "https://api.example.com/v1",
                "big",
                KeyUse::None,
                None
            ),
            written(Place::AnotherComputer, true)
        );
        assert_eq!(store.form().consent, Consent::Missing);
        // M5.2's client refuses to send until the consent is given: the
        // check comes before any connection.
        let client = store.client();
        let request = client
            .prepare(vec![kassensturz_ai::Message::user("Hi")], Vec::new())
            .expect("a request");
        assert_eq!(client.send(&request, None), Err(AiError::NoConsent));
        // "Test connection" too: the model list carries the key (M6-B132,
        // D-573), so it is refused before any connection.
        assert_eq!(
            store.test_connection(Some(secret("test-key-ui-b132")), None),
            Err(AiError::NoConsent)
        );

        assert!(store.give_consent(TODAY));
        assert_eq!(store.form().consent, Consent::Given(TODAY));
        let config = store.config().read();
        let consent = config.consent().expect("a consent");
        assert!(consent.covers(&config.provider().unwrap().address));

        // The same address again: still agreed. Another address: asked.
        assert_eq!(
            store.save(
                &mut keys,
                "https://api.example.com/v1",
                "other",
                KeyUse::None,
                None
            ),
            written(Place::AnotherComputer, false)
        );
        assert_eq!(
            store.save(
                &mut keys,
                "https://elsewhere.example.org/v1",
                "big",
                KeyUse::None,
                None
            ),
            written(Place::AnotherComputer, true)
        );
        assert_eq!(store.form().consent, Consent::Missing);

        // Taking it back: nothing covers the address.
        assert!(store.give_consent(TODAY));
        assert!(store.withdraw_consent());
        assert_eq!(store.form().consent, Consent::Missing);
        assert_eq!(store.config().read().consent(), None);
        let request = client
            .prepare(vec![kassensturz_ai::Message::user("Hi")], Vec::new())
            .expect("a request");
        assert_eq!(client.send(&request, None), Err(AiError::NoConsent));
    }

    #[test]
    fn a_consent_written_into_the_file_by_hand_is_no_consent() {
        // B-252 (attack A4): another program writes a consent straight
        // into the settings file. Without the seal of KassenSturz's own
        // consent screen it counts for nothing.
        let (_folder, _file, store) = on();
        let (_, mut keys) = keys();
        let address = "https://api.example.com/v1";
        store.save(&mut keys, address, "big", KeyUse::None, None);
        let forged = ConsentRecord::give(&ProviderAddress::parse(address).unwrap(), TODAY);
        for (name, value) in forged.entries() {
            assert!(store.put(name, &value));
        }
        assert_eq!(store.config().read().consent(), Some(&forged));
        assert_eq!(store.form().consent, Consent::Missing);
        let client = store.client();
        let request = client
            .prepare(vec![kassensturz_ai::Message::user("Hi")], Vec::new())
            .expect("a request");
        assert_eq!(client.send(&request, None), Err(AiError::NoConsent));
        assert_eq!(
            store.save(&mut keys, address, "big", KeyUse::None, None),
            written(Place::AnotherComputer, true)
        );

        // The consent screen seals it: then it counts.
        assert!(store.give_consent(TODAY));
        assert_eq!(store.form().consent, Consent::Given(TODAY));
        // A hand that changes the day in the file breaks the match.
        assert!(store.put(kassensturz_ai::CONSENT_DAY_KEY, "2026-01-01"));
        assert_eq!(store.form().consent, Consent::Missing);
    }

    #[test]
    fn a_consent_kept_only_until_close_says_so_and_why_it_is_asked_again() {
        // B-324: with nowhere to save secrets (Password storage: don't
        // save), the seal lives only in memory. The screen says the
        // consent holds until KassenSturz closes, and after a restart it
        // says why it asks again, though the file still names the day.
        let (_folder, file, mut store) = on();
        store.keys = Some(Arc::new(Mutex::new(ProviderKeys::new(None))));
        let (_, mut keys) = keys();
        let address = "https://api.example.com/v1";
        store.save(&mut keys, address, "big", KeyUse::None, None);
        assert_eq!(store.form().consent_unconfirmed, None);
        assert!(store.give_consent(TODAY));
        let form = store.form();
        assert_eq!(form.consent, Consent::Given(TODAY));
        assert!(form.consent_until_close);

        let mut after = Store::at(&file);
        after.keys = Some(Arc::new(Mutex::new(ProviderKeys::new(None))));
        let form = after.form();
        assert_eq!(form.consent, Consent::Missing);
        assert!(!form.consent_until_close);
        assert_eq!(form.consent_unconfirmed, Some(TODAY));
        // Agreeing again counts, until KassenSturz closes once more.
        assert!(after.give_consent(TODAY));
        assert_eq!(after.form().consent_unconfirmed, None);
    }

    #[test]
    fn a_consent_taken_back_is_gone_after_a_restart() {
        // B-319: a consent outlives a restart (D-202: per computer, in the
        // settings file with its seal in the keychain), so taking it back
        // must remove it for good. "Take my agreement back", in the page
        // and in the consent dialog while a consent is given, both call
        // `withdraw_consent`. A new store on the same file and keychain,
        // with fresh keys, is the next start of KassenSturz.
        let (_folder, file, mut store) = on();
        let keychain = Arc::new(MemoryKeychain::new());
        let own = || {
            Some(Arc::new(Mutex::new(ProviderKeys::new(Some(Box::new(
                Shared(keychain.clone()),
            ))))))
        };
        store.keys = own();
        let (_, mut keys) = keys();
        let address = "https://api.example.com/v1";
        store.save(&mut keys, address, "big", KeyUse::None, None);
        assert!(store.give_consent(TODAY));

        assert!(!store.form().consent_until_close, "the seal is saved");

        // The next start still has the consent, sealed in the keychain.
        let mut again = Store::at(&file);
        again.keys = own();
        assert_eq!(again.form().consent, Consent::Given(TODAY));
        assert!(!again.form().consent_until_close);
        assert!(again.withdraw_consent());
        drop(again);

        // The start after that reads no consent: none in the file, no seal
        // in the keychain, and the client refuses to send.
        let mut after = Store::at(&file);
        after.keys = own();
        assert_eq!(after.form().consent, Consent::Missing);
        assert_eq!(after.config().read().consent(), None);
        assert_eq!(keychain.len(), 0, "the seal is gone too");
        let client = after.client();
        let request = client
            .prepare(vec![kassensturz_ai::Message::user("Hi")], Vec::new())
            .expect("a request");
        assert_eq!(client.send(&request, None), Err(AiError::NoConsent));
        // Saving the same address again asks for consent again.
        assert_eq!(
            after.save(&mut keys, address, "big", KeyUse::None, None),
            written(Place::AnotherComputer, true)
        );
    }

    #[test]
    fn a_consent_counts_until_close_when_the_keychain_cant_save_its_seal() {
        // B-259: with the keychain refusing to save (e.g. a wallet that
        // can't be opened), "I agree" used to say the settings couldn't be
        // saved, and the chat refused the provider with `ai.no-consent`.
        let (_folder, _file, mut store) = on();
        let (memory, own) = keys();
        store.keys = Some(Arc::new(Mutex::new(own)));
        let (_, mut keys) = keys();
        let address = "https://192.0.2.10:1234/v1";
        store.save(&mut keys, address, "m", KeyUse::None, None);
        assert_eq!(store.form().consent, Consent::Missing);

        memory.fail_with(Some(KeychainError::Unavailable));
        assert!(store.give_consent(TODAY), "the consent is written");
        assert_eq!(store.form().consent, Consent::Given(TODAY));
        // The screen says it holds only until KassenSturz closes (B-324).
        assert!(store.form().consent_until_close);
        let client = store.client();
        let request = client
            .prepare(vec![kassensturz_ai::Message::user("Hi")], Vec::new())
            .expect("a request");
        // TEST-NET-1 is never reached: anything but a missing consent.
        assert_ne!(client.send(&request, None), Err(AiError::NoConsent));
        assert_eq!(memory.len(), 0, "nothing reached the keychain");

        // Taking it back still works with the keychain refusing.
        assert!(store.withdraw_consent());
        assert_eq!(store.form().consent, Consent::Missing);
        assert_eq!(client.send(&request, None), Err(AiError::NoConsent));
    }

    #[test]
    fn a_remote_server_without_a_model_yet_can_be_agreed_to() {
        // B-398 (#1200): with a remote address saved and the model still
        // empty, "I agree" wrote the consent but said it couldn't, so the
        // models could never be listed.
        let (_folder, file, store) = on();
        let (_, mut keys) = keys();
        let address = "https://api.example.com/v1";
        assert_eq!(
            store.save(&mut keys, address, "", KeyUse::None, None),
            written(Place::AnotherComputer, true)
        );
        assert!(
            store.give_consent(TODAY),
            "the consent is written and says so"
        );
        assert_eq!(store.form().consent, Consent::Given(TODAY));
        let again = Store::at(&file);
        assert!(again.config().read().consent().is_some_and(|consent| {
            consent.covers(&again.config().read().connection().unwrap().address)
        }));
        // Choosing the model later keeps the consent for the same server.
        store.save(&mut keys, address, "big", KeyUse::None, None);
        assert_eq!(store.form().consent, Consent::Given(TODAY));
        assert!(store.withdraw_consent());
        assert_eq!(store.form().consent, Consent::Missing);
    }

    #[test]
    fn a_provider_on_this_computer_needs_no_consent_and_none_is_recorded_for_nothing() {
        let (_folder, _file, store) = on();
        assert!(!store.give_consent(TODAY), "no provider yet");
        let (_, mut keys) = keys();
        store.save(
            &mut keys,
            "http://127.0.0.1:1234/v1",
            "m",
            KeyUse::None,
            None,
        );
        assert_eq!(store.form().consent, Consent::NotNeeded);
        assert!(store.withdraw_consent(), "nothing to take back is fine");
    }

    #[test]
    fn switching_the_password_storage_takes_the_saved_key_out() {
        // M6-B134, D-575: the key leaves the old place with the PINs and
        // is remembered until KassenSturz closes.
        let (_folder, _file, store) = on();
        let (memory, mut keys) = keys();
        let cloud = "https://api.example.com/v1";
        store.save(
            &mut keys,
            cloud,
            "big",
            KeyUse::Saved,
            Some(secret("test-key-ui-b134")),
        );
        assert_eq!(memory.len(), 1);
        store.remove_saved_key(&mut keys).expect("removed");
        assert_eq!(memory.len(), 0);
        keys.use_store(None);
        assert_eq!(
            store.key_for(&keys, None).unwrap(),
            Some(secret("test-key-ui-b134"))
        );
        // Nothing set up: nothing to take out.
        let (_other_folder, _other_file, empty) = on();
        empty.remove_saved_key(&mut keys).expect("nothing to do");
    }

    #[test]
    fn a_key_is_kept_as_chosen_and_never_in_the_settings_file() {
        let (_folder, file, store) = on();
        let (memory, mut keys) = keys();
        let cloud = "https://api.example.com/v1";
        store.save(
            &mut keys,
            cloud,
            "big",
            KeyUse::Saved,
            Some(secret("test-key-ui-1")),
        );
        assert_eq!(memory.len(), 1);
        let filed = SecretKey::new("ai-key", "https:api.example.com:443").unwrap();
        assert_eq!(memory.read(&filed).unwrap(), Some(secret("test-key-ui-1")));
        let text = std::fs::read_to_string(&file).expect("settings file");
        assert!(!text.contains("test-key-ui-1"), "{text}");
        assert!(text.contains("ProviderKey=save"), "{text}");

        // Saving again with the field empty keeps the saved key.
        store.save(&mut keys, cloud, "other", KeyUse::Saved, None);
        assert_eq!(memory.len(), 1);

        // The test gets the kept key unless one is typed for it.
        assert_eq!(
            store.key_for(&keys, None).unwrap(),
            Some(secret("test-key-ui-1"))
        );
        assert_eq!(
            store.key_for(&keys, Some(secret("typed"))).unwrap(),
            Some(secret("typed"))
        );

        // Another server never keeps the old server's key.
        store.save(
            &mut keys,
            "https://other.example.com/v1",
            "big",
            KeyUse::Saved,
            None,
        );
        assert_eq!(memory.len(), 0);
        assert_eq!(store.key_for(&keys, None).unwrap(), None);

        // Neither does a change to typing it each time.
        store.save(
            &mut keys,
            cloud,
            "big",
            KeyUse::Saved,
            Some(secret("test-key-ui-2")),
        );
        assert_eq!(memory.len(), 1);
        store.save(&mut keys, cloud, "big", KeyUse::AskEachTime, None);
        assert_eq!(memory.len(), 0);

        // Removing on request.
        store.save(
            &mut keys,
            cloud,
            "big",
            KeyUse::Saved,
            Some(secret("test-key-ui-3")),
        );
        store.forget_key(&mut keys).expect("removed");
        assert_eq!(memory.len(), 0);
        let text = std::fs::read_to_string(&file).expect("settings file");
        assert!(!text.contains("test-key-ui"), "{text}");
    }

    #[test]
    fn a_key_that_cannot_be_kept_is_reported_and_the_settings_stay_saved() {
        let (_folder, _file, store) = on();
        let (memory, mut keys) = keys();
        memory.fail_with(Some(KeychainError::Unavailable));
        let saved = store.save(
            &mut keys,
            "https://api.example.com/v1",
            "big",
            KeyUse::Saved,
            Some(secret("test-key-ui-4")),
        );
        assert_eq!(
            saved,
            Saved::Written {
                place: Place::AnotherComputer,
                consent_needed: true,
                key_error: Some(AiError::Keychain)
            }
        );
        assert_eq!(store.form().address, "https://api.example.com/v1");
        assert!(!format!("{saved:?}").contains("test-key-ui-4"));
    }

    #[test]
    fn the_test_asks_the_saved_provider_and_needs_ai_on() {
        let folder = TestFolder::new();
        let store = Store::at(&folder.join("kassensturzrc"));
        assert_eq!(store.test_connection(None, None), Err(AiError::Off));
        assert!(store.put(ai_switch::ENABLED_KEY, ai_switch::ON));
        assert_eq!(store.test_connection(None, None), Err(AiError::NoProvider));
        let (_, mut keys) = keys();

        // Nothing is listening on port 1 of this computer.
        store.save(&mut keys, "http://127.0.0.1:1/v1", "m", KeyUse::None, None);
        assert_eq!(store.test_connection(None, None), Err(AiError::Unreachable));

        // The fake model never connects, and keeps the key rules.
        let found = store.test_connection(None, Some(DemoModel::Functions));
        assert_eq!(
            found.map(|found| found.models),
            Ok(vec![SCRIPTED_MODEL.to_owned()])
        );
        store.save(
            &mut keys,
            "http://127.0.0.1:1/v1",
            "m",
            KeyUse::AskEachTime,
            None,
        );
        assert_eq!(
            store.test_connection(None, Some(DemoModel::Functions)),
            Err(AiError::KeyNeeded)
        );
        let found =
            store.test_connection(Some(secret("test-key-ui-5")), Some(DemoModel::Functions));
        assert_eq!(
            found.map(|found| found.models),
            Ok(vec![SCRIPTED_MODEL.to_owned()])
        );
    }

    #[test]
    fn the_example_request_is_the_real_first_request_and_can_be_redacted() {
        let (_folder, _file, store) = on();
        let (_, mut keys) = keys();
        assert_eq!(store.sample("", TODAY), Err(AiError::NoProvider));
        store.save(
            &mut keys,
            "https://api.example.com/v1",
            "big",
            KeyUse::Saved,
            Some(secret("test-key-ui-6")),
        );
        let (preview, replaced) = store.sample("", TODAY).expect("a sample");
        assert_eq!(replaced, 0);
        assert!(preview.contains(SAMPLE_QUESTION), "{preview}");
        assert!(preview.contains("\"big\""), "{preview}");
        // The example holds what a real question would hold now: with
        // nothing allowed yet (D-252), no function is offered.
        assert!(
            !preview.contains("search_transactions"),
            "nothing is read until the user allows it"
        );
        assert!(
            !preview.contains("test-key-ui-6"),
            "the key is added after the preview"
        );

        let (preview, replaced) = store.sample("food", TODAY).expect("a sample");
        assert!(replaced >= 1);
        assert!(!preview.contains("food"), "{preview}");

        // AI off: nothing is built.
        assert!(store.put(ai_switch::ENABLED_KEY, "false"));
        assert_eq!(store.sample("", TODAY), Err(AiError::Off));
    }

    #[test]
    fn the_statement_is_the_six_things_the_page_has_sentences_for() {
        assert_eq!(
            statement_words(),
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
    fn a_new_place_for_saved_keys_keeps_what_the_app_remembers() {
        // Only `Nowhere`: the system keychain isn't used by tests.
        with_keys_in(SecretStorage::Nowhere, |keys| {
            let address = ProviderAddress::parse("http://localhost:1234/v1").unwrap();
            keys.keep(&address, KeyUse::UntilClose, secret("test-key-ui-7"))
                .unwrap();
        });
        with_keys_in(SecretStorage::Nowhere, |keys| {
            let address = ProviderAddress::parse("http://localhost:1234/v1").unwrap();
            assert_eq!(
                keys.get(&address, KeyUse::UntilClose).unwrap(),
                Some(secret("test-key-ui-7")),
                "the same keys serve the settings and the chat"
            );
            keys.forget(&address).unwrap();
        });
    }

    #[test]
    fn the_kept_result_is_tied_to_the_address_and_model_it_was_found_for() {
        let (_folder, _file, store) = on();
        let (_, mut keys) = keys();
        let address = "http://127.0.0.1:1/v1";
        store.save(&mut keys, address, "small", KeyUse::None, None);
        assert_eq!(store.form().capability, None, "nothing found yet");
        let found = Capability {
            functions: Some(true),
            context_tokens: Some(4096),
        };
        store.keep_capability(address, "small", found);
        assert_eq!(store.form().capability, Some(found));
        assert!(found.context_small());
        assert!(
            !Capability {
                functions: None,
                context_tokens: Some(8192)
            }
            .context_small()
        );
        store.save(&mut keys, address, "other", KeyUse::None, None);
        assert_eq!(store.form().capability, None, "another model is untested");
        store.save(
            &mut keys,
            "http://127.0.0.1:2/v1",
            "small",
            KeyUse::None,
            None,
        );
        assert_eq!(store.form().capability, None, "another address is untested");
        store.save(&mut keys, address, "small", KeyUse::None, None);
        assert_eq!(
            store.form().capability,
            Some(found),
            "back to the tested one"
        );
        // A later test replaces the result; one that found nothing clears it.
        store.keep_capability(
            address,
            "small",
            Capability {
                functions: Some(false),
                context_tokens: None,
            },
        );
        assert_eq!(store.form().capability.unwrap().functions, Some(false));
        store.keep_capability(address, "small", Capability::default());
        assert_eq!(store.form().capability, None);
    }

    #[test]
    fn without_a_model_only_the_list_is_asked() {
        let (_folder, _file, store) = on();
        let (_, mut keys) = keys();
        store.save(
            &mut keys,
            kassensturz_ai::SCRIPTED_ADDRESS,
            "",
            KeyUse::None,
            None,
        );
        let found = store
            .test_connection(None, Some(DemoModel::Functions))
            .unwrap();
        assert_eq!(found.functions, Functions::NoModel);
        assert_eq!(
            store.form().capability,
            None,
            "nothing is kept without a model"
        );
        assert_eq!(store.capability_request(), "");
    }

    #[test]
    fn nothing_is_asked_before_a_model_is_chosen_or_the_user_agreed() {
        // For a provider on another computer the list is refused without
        // consent already (D-573); the function test checks again (D-035),
        // so `ask` must not even run.
        let never = || -> Result<FunctionCalling, AiError> { panic!("nothing may be sent") };
        assert_eq!(ask_functions(false, false, never), Functions::NoModel);
        assert_eq!(ask_functions(false, true, never), Functions::NoModel);
        assert_eq!(ask_functions(true, true, never), Functions::NoConsent);
        assert_eq!(
            ask_functions(true, false, || Ok(FunctionCalling::Yes)),
            Functions::Yes
        );
        assert_eq!(
            ask_functions(true, false, || Err(AiError::NoConsent)),
            Functions::NoConsent,
            "the client's own check of the consent is the same answer"
        );
    }

    #[test]
    fn the_fake_model_answers_the_function_test_without_connecting() {
        let (_folder, _file, store) = on();
        let (_, mut keys) = keys();
        store.save(
            &mut keys,
            kassensturz_ai::SCRIPTED_ADDRESS,
            SCRIPTED_MODEL,
            KeyUse::None,
            None,
        );
        let yes = store
            .test_connection(None, Some(DemoModel::Functions))
            .unwrap();
        assert_eq!(yes.functions, Functions::Yes);
        assert_eq!(yes.context_tokens, None);
        let no = store
            .test_connection(None, Some(DemoModel::NoFunctions))
            .unwrap();
        assert_eq!(no.functions, Functions::No);
        assert_eq!(store.form().capability.unwrap().functions, Some(false));
    }

    #[test]
    fn with_ai_off_nothing_is_asked_and_nothing_is_kept() {
        let folder = TestFolder::new();
        let store = Store::at(&folder.join("kassensturzrc"));
        assert_eq!(
            store.test_connection(None, Some(DemoModel::Functions)),
            Err(AiError::Off)
        );
        assert_eq!(store.form().capability, None);
    }

    /// A store with a provider on another computer and the user's agreement
    /// to it, as the app leaves them (D-936's "current format").
    fn agreed() -> (TestFolder, std::path::PathBuf, Store, ProviderKeys) {
        let (folder, file, store) = on();
        let (_, mut keys) = keys();
        store.save(
            &mut keys,
            "https://api.example.com/v1",
            "big",
            KeyUse::None,
            None,
        );
        assert!(store.give_consent(TODAY));
        (folder, file, store, keys)
    }

    #[test]
    fn a_file_without_the_key_asks_every_time_and_turning_it_off_changes_nothing_else() {
        let (_folder, file, store, _keys) = agreed();
        // The file as the version before this key left it.
        let before = std::fs::read_to_string(&file).unwrap();
        assert!(!before.contains(kassensturz_ai::REQUEST_REVIEW_OFF_KEY));
        assert!(!store.review_skipped());
        assert!(!store.form().review_off);

        assert!(store.set_review_off(true));
        assert!(store.review_skipped());
        assert!(store.form().review_off);

        // A copy of the file as it was is kept next to it, once, and it
        // reads as the old format; everything else in the file is as before.
        let copy = file.with_file_name(format!("kassensturzrc{SETTINGS_BACKUP_SUFFIX}"));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), before);
        assert!(AiConfig::from_text(&before).review_off().is_none());
        let after = std::fs::read_to_string(&file).unwrap();
        for line in before.lines() {
            assert!(after.lines().any(|kept| kept == line), "{line:?} lost");
        }
        assert_eq!(
            after.lines().count(),
            before.lines().count() + 1,
            "one new line: {after}"
        );

        // Choosing again does not copy over the first copy.
        assert!(store.set_review_off(false));
        assert!(!store.review_skipped());
        assert!(store.set_review_off(true));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), before);
    }

    #[test]
    fn the_store_app_keeps_the_copy_in_its_own_folder() {
        // B-435: in the Store app the copy goes to KassenSturz's own folder,
        // which needn't exist yet, and not next to the settings file.
        let (folder, file, mut store, _keys) = agreed();
        let before = std::fs::read_to_string(&file).unwrap();
        let own = folder.path().join("Documents").join("KassenSturz");
        store.backup_folder = Some(own.clone());
        assert!(store.set_review_off(true));
        let copy = own.join(format!("kassensturzrc{SETTINGS_BACKUP_SUFFIX}"));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), before);
        assert!(
            !file
                .with_file_name(format!("kassensturzrc{SETTINGS_BACKUP_SUFFIX}"))
                .exists()
        );

        // Never overwritten.
        assert!(store.set_review_off(false));
        assert!(store.set_review_off(true));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), before);
    }

    #[test]
    fn a_copy_already_next_to_the_file_counts_in_the_store_app() {
        // A copy made next to the file by the version before B-435 holds the
        // file as it was first; no second copy of a later state is made.
        let (folder, file, mut store, _keys) = agreed();
        assert!(store.set_review_off(true));
        assert!(store.set_review_off(false));
        assert!(
            file.with_file_name(format!("kassensturzrc{SETTINGS_BACKUP_SUFFIX}"))
                .exists()
        );
        let own = folder.path().join("own");
        store.backup_folder = Some(own.clone());
        assert!(store.set_review_off(true));
        assert!(!own.exists());
    }

    #[test]
    fn no_copy_no_write_in_the_store_app() {
        // The own folder can't be made (a file stands in its place): the key
        // is not written.
        let (folder, _file, mut store, _keys) = agreed();
        let blocked = folder.path().join("blocked");
        std::fs::write(&blocked, "").unwrap();
        store.backup_folder = Some(blocked.join("KassenSturz"));
        assert!(!store.set_review_off(true));
        assert!(!store.review_skipped());
        assert_eq!(store.text(kassensturz_ai::REQUEST_REVIEW_OFF_KEY), "");
    }

    #[test]
    fn the_skip_ends_with_the_agreement_the_address_or_a_new_statement() {
        // Taking the agreement back.
        let (_folder, _file, store, _keys) = agreed();
        assert!(store.set_review_off(true));
        assert!(store.withdraw_consent());
        assert!(!store.review_skipped());
        assert_eq!(store.text(kassensturz_ai::REQUEST_REVIEW_OFF_KEY), "");
        // Agreeing again is a new decision: the requests are shown.
        assert!(store.give_consent(TODAY));
        assert!(!store.review_skipped());

        // Another address, also when the first is typed back later.
        let (_folder, _file, store, mut keys) = agreed();
        assert!(store.set_review_off(true));
        store.save(
            &mut keys,
            "https://other.example.com/v1",
            "big",
            KeyUse::None,
            None,
        );
        assert!(!store.review_skipped());
        store.save(
            &mut keys,
            "https://api.example.com/v1",
            "big",
            KeyUse::None,
            None,
        );
        assert!(
            !store.review_skipped(),
            "the first address asks again after the detour"
        );

        // A consent of an older statement doesn't count, and with it the
        // skip doesn't.
        let (_folder, _file, store, _keys) = agreed();
        assert!(store.set_review_off(true));
        assert!(store.put(kassensturz_ai::CONSENT_STATEMENT_KEY, "1"));
        assert!(!store.review_skipped());
        assert!(!store.form().review_off);

        // Nothing but the file's own word counts: a key for an address that
        // is not the provider's does nothing.
        let (_folder, _file, store, _keys) = agreed();
        assert!(store.put(
            kassensturz_ai::REQUEST_REVIEW_OFF_KEY,
            "https://elsewhere.example.com/v1"
        ));
        assert!(!store.review_skipped());
    }

    #[test]
    fn the_skip_is_refused_without_an_agreement_or_on_this_computer() {
        // No agreement.
        let (_folder, _file, store) = on();
        let (_, mut keys) = keys();
        store.save(
            &mut keys,
            "https://api.example.com/v1",
            "big",
            KeyUse::None,
            None,
        );
        assert!(!store.set_review_off(true));
        assert_eq!(store.text(kassensturz_ai::REQUEST_REVIEW_OFF_KEY), "");

        // A provider on this computer has nothing to skip.
        let (_folder, _file, store) = on();
        store.save(
            &mut keys,
            "http://localhost:11434/v1",
            "m",
            KeyUse::None,
            None,
        );
        assert!(!store.set_review_off(true));
    }

    #[test]
    fn a_skip_that_cant_be_cleared_stops_a_new_agreement_and_a_new_address() {
        let (_folder, _file, store, mut keys) = agreed();
        assert!(store.set_review_off(true));
        *store.refused_key.lock().unwrap() = kassensturz_ai::REQUEST_REVIEW_OFF_KEY.into();

        // A new agreement is not given, so nothing changes under the skip.
        let consent_before = store.text(kassensturz_ai::CONSENT_DAY_KEY);
        assert!(!store.give_consent(Date::constant(2026, 11, 26)));
        assert_eq!(store.text(kassensturz_ai::CONSENT_DAY_KEY), consent_before);
        assert!(store.review_skipped());

        // Another address is not saved either; the provider stays as it was.
        assert_eq!(
            store.save(
                &mut keys,
                "https://other.example.com/v1",
                "big",
                KeyUse::None,
                None
            ),
            Saved::NotWritten
        );
        assert_eq!(
            store.text(kassensturz_ai::ADDRESS_KEY),
            "https://api.example.com/v1"
        );
        assert!(store.review_skipped());

        // Taking the agreement back says it couldn't clear the skip, but the
        // skip no longer counts: it needs the agreement.
        assert!(!store.withdraw_consent());
        assert!(!store.review_skipped());
    }

    #[test]
    fn consent_and_review_off_survive_restart_when_primary_store_is_locked() {
        // B-470, D-1009: with KeePassXC chosen for secrets and closed at
        // runtime/restart, the non-secret consent seal lives in the separate
        // system keychain so consent and request-review-off survive restart.
        let (_folder, file, mut store) = on();
        let primary = Arc::new(MemoryKeychain::new());
        let consent_store = Arc::new(MemoryKeychain::new());
        primary.fail_with(Some(KeychainError::KeePassXcUnavailable));
        let own = || {
            Some(Arc::new(Mutex::new(ProviderKeys::with_consent_store(
                Some(Box::new(Shared(primary.clone()))),
                Some(Box::new(Shared(consent_store.clone()))),
            ))))
        };
        store.keys = own();
        let (_, mut save_keys) = keys();
        let address = "https://api.example.com/v1";
        assert_eq!(
            store.save(&mut save_keys, address, "big", KeyUse::None, None),
            written(Place::AnotherComputer, true)
        );

        let (written_ok, seal_err) = store.give_consent_noting(TODAY);
        assert!(written_ok);
        assert_eq!(seal_err, None);
        assert!(store.set_review_off(true));
        let form = store.form();
        assert_eq!(form.consent, Consent::Given(TODAY));
        assert!(form.review_off);
        assert!(!form.consent_until_close);
        assert_eq!(form.consent_unconfirmed, None);

        // Fresh Store reload (simulating app restart while KeePassXC stays closed).
        let mut after = Store::at(&file);
        after.keys = own();
        let form = after.form();
        assert_eq!(form.consent, Consent::Given(TODAY));
        assert!(form.review_off);
        assert!(!form.consent_until_close);
        assert_eq!(form.consent_unconfirmed, None);
        assert!(after.review_skipped());
        assert_eq!(primary.len(), 0);
        assert_eq!(consent_store.len(), 1);
    }

    #[test]
    fn a_keychain_that_cant_be_read_is_told_apart_from_a_consent_never_given() {
        // #1490: after a restart the file still holds the consent; the form
        // says whether the seal is missing or the keychain couldn't be read.
        let (_folder, file, mut store) = on();
        let consent_store = Arc::new(MemoryKeychain::new());
        let own = || {
            Some(Arc::new(Mutex::new(ProviderKeys::with_consent_store(
                None,
                Some(Box::new(Shared(consent_store.clone()))),
            ))))
        };
        store.keys = own();
        let (_, mut save_keys) = keys();
        let _ = store.save(
            &mut save_keys,
            "https://api.example.com/v1",
            "big",
            KeyUse::None,
            None,
        );
        assert!(store.give_consent(TODAY));

        // Restart, keychain unreadable.
        consent_store.fail_with(Some(KeychainError::Unavailable));
        let mut after = Store::at(&file);
        after.keys = own();
        let form = after.form();
        assert_eq!(form.consent, Consent::Missing);
        assert_eq!(form.consent_unconfirmed, Some(TODAY));
        assert!(form.consent_keychain_unreadable);

        // Restart, keychain readable but the seal is gone: not "unreadable".
        let empty = Arc::new(MemoryKeychain::new());
        let mut after = Store::at(&file);
        after.keys = Some(Arc::new(Mutex::new(ProviderKeys::with_consent_store(
            None,
            Some(Box::new(Shared(empty))),
        ))));
        let form = after.form();
        assert_eq!(form.consent, Consent::Missing);
        assert!(!form.consent_keychain_unreadable);
    }
}
