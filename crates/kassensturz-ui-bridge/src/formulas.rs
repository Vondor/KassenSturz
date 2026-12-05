// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the formula field and the figures that use a formula need from the
//! open book (M6b.7, D-322): the result of a formula as text with what it
//! counted, its mistake in plain codes with the place marked, the functions
//! and the names to complete while the user types. No Qt in this file:
//! `formulas_model.rs` hands the result to QML.
//!
//! A formula is worked out by `kassensturz-report` and reaches QML as text
//! (D-065); the only numbers are the per-mille of a progress bar, which
//! place a mark and are never read back. The Rust side writes no message
//! (D-034): a mistake is a code with its parameters, and `FormError.qml`
//! has the words.

use kassensturz_core::{CurrencyCode, Report};
use kassensturz_report::{
    Counted, FUNCTIONS, Formula, FormulaValue, KnownName, NumberForm, Period, PlanFigure,
    ReportError, Source, Term, TextFormat,
};
use kassensturz_store::Book;

use crate::charts::{AppText, ChartsError, period};
use crate::errors::{ErrorText, report_text};
use crate::format::Locale;
use crate::scope::{FilterView, Scope};

/// The most characters of the formula shown before and after a mistake.
const EXCERPT_CHARS: usize = 24;

/// The most names listed inside a category in "counts Pets (with Vet, ...)".
const INSIDE_SHOWN: usize = 3;

/// The most names offered while the user types.
const SUGGESTIONS: usize = 6;

/// What the screen asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// `this-month`, `last-month`, `last-12-months`, `this-year`,
    /// `last-year` or a month as `YYYY-MM`: the figure's period.
    pub period: String,
    /// The formula.
    pub text: String,
    /// Whether `text` is written in the user's number format, as the user
    /// types it, rather than in the form the book stores (D-295).
    pub typed: bool,
    /// For a progress bar: the formula of what a full bar stands for, in the
    /// same form as `text`, or empty for none. `None` when the figure is
    /// not shown as a bar.
    pub target: Option<String>,
    /// The filters the dashboard puts on the component (M6c.7, D-350).
    pub scope: Scope,
}

/// One category or group a formula counted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Its name; a category's path from the top-level category down, joined
    /// by " > ". Empty for all income and all spending.
    pub name: String,
    /// `income` or `spending` for `Income.ALL` and `Spending.ALL`, and
    /// `plans-out-due`, `plans-in-due`, `plans-out-overdue` or
    /// `plans-in-overdue` for a figure of the plans (D-826), which the app
    /// words itself (D-034); empty for a category or group.
    pub all: &'static str,
    /// The first names of what is counted with it.
    pub inside: Vec<String>,
    /// How many more there are than `inside` lists.
    pub inside_more: usize,
    /// Whether it was counted for the figure's own period.
    pub own_period: bool,
    /// The month it was counted for when that is one whole month, else
    /// empty.
    pub month: String,
    /// The first and the last day it was counted for.
    pub first_day: String,
    /// See `first_day`.
    pub last_day: String,
}

/// The result of a formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// `amount`, `percent` or `number`.
    pub kind: &'static str,
    /// The figure.
    pub value: String,
    /// The figure with all its decimal places, also when the user chose to
    /// see fewer; the same as `value` for a percent or a number.
    pub exact_value: String,
    /// Whether the figure is below zero.
    pub negative: bool,
    /// The currency code of an amount; empty for the others.
    pub currency: String,
    /// For a progress bar: 0 to 1000, how full it is: a percent as it is, or
    /// the figure as a share of the target.
    pub permille: Option<i32>,
    /// The target's figure as text, when the bar has one.
    pub target: String,
    /// What it counted.
    pub counted: Vec<Line>,
    /// The marks and notes about the filters.
    pub filter: FilterView,
}

/// A formula that cannot be worked out, with the place marked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mistake {
    /// The code and its parameters, including how the user's number format
    /// writes a separator (`separator`) and a decimal mark (`decimal`).
    pub error: ErrorText,
    /// The characters before the place of the mistake, with "…" in front
    /// when there are more.
    pub before: String,
    /// The characters from the place on, with "…" at the end when there are
    /// more.
    pub after: String,
}

/// What a formula gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// There is no formula.
    Empty,
    /// The figure and what it counted.
    Shown(Shown),
    /// The filters choose nothing, so there is no figure: the component
    /// says so instead of drawing zeros (D-350).
    Nothing(FilterView),
    /// Why there is no figure.
    Mistake(Mistake),
}

/// How the user's number format writes a formula (D-295).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Writing {
    /// Between the parts of a call.
    pub separator: &'static str,
    /// Between the whole part of a number and its decimal places.
    pub decimal: &'static str,
}

pub(crate) fn form(locale: &impl Locale) -> NumberForm {
    if locale.decimal_point() == "," {
        NumberForm::DecimalComma
    } else {
        NumberForm::DecimalPoint
    }
}

/// The form formulas are written in for the user's number format.
pub fn number_form(locale: &impl Locale) -> Writing {
    match form(locale) {
        NumberForm::DecimalComma => Writing {
            separator: ";",
            decimal: ",",
        },
        NumberForm::DecimalPoint => Writing {
            separator: ",",
            decimal: ".",
        },
    }
}

fn excerpt(text: &str, position: usize) -> (String, String) {
    let chars: Vec<char> = text.chars().collect();
    let at = position.saturating_sub(1).min(chars.len());
    let from = at.saturating_sub(EXCERPT_CHARS);
    let to = (at + EXCERPT_CHARS).min(chars.len());
    let dots = |cut: bool| if cut { "…" } else { "" };
    (
        format!(
            "{}{}",
            dots(from > 0),
            chars[from..at].iter().collect::<String>()
        ),
        format!(
            "{}{}",
            chars[at..to].iter().collect::<String>(),
            dots(to < chars.len())
        ),
    )
}

/// The mistake in how a formula writes a period (`@"last 0 days"`), if it
/// has one: the same reasons the formula's own reader gives, for a field that
/// checks names itself and so cannot tell a period from a name (B-351).
pub fn period_mistake(book: &Book, locale: &impl Locale, text: &str) -> Option<Mistake> {
    let text = text.trim();
    let written = if text.starts_with('=') {
        text.to_owned()
    } else {
        format!("={text}")
    };
    match parse(&written, true, locale) {
        Err(error @ (ReportError::FormulaPeriodCount { .. } | ReportError::BadPeriod)) => {
            Some(mistake(book, locale, &written, &error, false))
        }
        _ => None,
    }
}

fn mistake(
    book: &Book,
    locale: &impl Locale,
    text: &str,
    error: &ReportError,
    in_target: bool,
) -> Mistake {
    let report = error.report();
    let mut shown = report_text(book, &report, locale);
    let writing = number_form(locale);
    shown
        .params
        .push(("separator", writing.separator.to_owned()));
    shown.params.push(("decimal", writing.decimal.to_owned()));
    // A mistake of a progress bar's target says so (like a Part's number in
    // a transaction's messages).
    if in_target {
        shown.params.push(("target", "yes".to_owned()));
    }
    let position = shown
        .params
        .iter()
        .find(|(name, _)| *name == "position")
        .and_then(|(_, value)| value.parse::<usize>().ok());
    let (before, after) = position.map_or_else(Default::default, |at| excerpt(text, at));
    Mistake {
        error: shown,
        before,
        after,
    }
}

fn line(
    text: &AppText<'_, impl Locale>,
    locale: &impl Locale,
    counted: &Counted,
    own: Period,
) -> Line {
    let first = counted.period.first();
    let last = counted.period.last();
    let whole_month = first.day() == 1 && last == first.last_of_month();
    Line {
        name: counted.path.join(" > "),
        all: match counted.of {
            Term::Member(_) => "",
            Term::AllIncome => "income",
            Term::AllSpending => "spending",
            // The plain words of the plans' figures (D-826), up to
            // `last_day`.
            Term::Plans(PlanFigure::OutDue) => "plans-out-due",
            Term::Plans(PlanFigure::InDue) => "plans-in-due",
            Term::Plans(PlanFigure::OutOverdue) => "plans-out-overdue",
            Term::Plans(PlanFigure::InOverdue) => "plans-in-overdue",
        },
        inside: counted.inside.iter().take(INSIDE_SHOWN).cloned().collect(),
        inside_more: counted.inside.len().saturating_sub(INSIDE_SHOWN),
        own_period: counted.period == own,
        month: if whole_month {
            text.month(first)
        } else {
            String::new()
        },
        first_day: locale.short_date(first),
        last_day: locale.short_date(last),
    }
}

/// The currency of a result with no money at all: the first the book uses.
fn fallback_currency(book: &Book) -> CurrencyCode {
    book.currencies()
        .ok()
        .and_then(|used| used.first().map(|currency| currency.code()))
        .unwrap_or(CurrencyCode::new("EUR").expect("EUR is a valid code"))
}

/// A formula worked out: its figure and what it counted.
struct Worked {
    value: FormulaValue,
    counted: Vec<Line>,
    filter: FilterView,
}

fn parse(text: &str, typed: bool, locale: &impl Locale) -> Result<Formula, ReportError> {
    if typed {
        Formula::parse_users(text, form(locale))
    } else {
        Formula::parse(text)
    }
}

fn work(
    book: &Book,
    locale: &impl Locale,
    formula: &Formula,
    figure: Period,
    scope: &Scope,
) -> Result<Worked, ReportError> {
    let span = formula.span(figure)?;
    // The plans are read only for a formula that names them (D-826).
    let source = if formula.names_plans() {
        Source::read_with_plans(book, span, locale.today())?
    } else {
        Source::read(book, span)?
    };
    let (filter, view) = scope.resolve(book, &source)?;
    let result = formula.evaluate(&source, figure, &filter, fallback_currency(book))?;
    let text = AppText::new(book, locale);
    let counted = result
        .counted
        .iter()
        .map(|counted| line(&text, locale, counted, figure))
        .collect();
    Ok(Worked {
        value: result.value,
        counted,
        filter: view,
    })
}

/// The figure as text, with the fill of a bar and the text of its target.
fn shown(
    book: &Book,
    locale: &impl Locale,
    worked: Worked,
    permille: Option<i32>,
    target: String,
) -> Shown {
    let text = AppText::new(book, locale);
    let counted = worked.counted;
    let filter = worked.filter;
    match worked.value {
        FormulaValue::Amount(money) => Shown {
            kind: "amount",
            value: text.amount(money),
            exact_value: text.exact(money),
            negative: money.is_negative(),
            currency: money.currency().to_string(),
            permille,
            target,
            counted,
            filter,
        },
        FormulaValue::Percent(percent) => {
            let shown = text.percent(percent);
            Shown {
                kind: "percent",
                exact_value: shown.clone(),
                value: shown,
                negative: percent.tenths() < 0,
                currency: String::new(),
                permille,
                target,
                counted,
                filter,
            }
        }
        FormulaValue::Number { hundredths } => {
            let shown = text.number(hundredths);
            Shown {
                kind: "number",
                exact_value: shown.clone(),
                value: shown,
                negative: hundredths < 0,
                currency: String::new(),
                permille,
                target,
                counted,
                filter,
            }
        }
    }
}

/// The text of a figure, as a card writes it.
fn figure_text(book: &Book, locale: &impl Locale, value: FormulaValue) -> String {
    let text = AppText::new(book, locale);
    match value {
        FormulaValue::Amount(money) => text.amount(money),
        FormulaValue::Percent(percent) => text.percent(percent),
        FormulaValue::Number { hundredths } => text.number(hundredths),
    }
}

/// A bar's fill in per-mille: 0 to 1000, never more or less.
fn permille(tenths: i64) -> i32 {
    i32::try_from(tenths.clamp(0, 1000)).unwrap_or(0)
}

/// Works the bar out: the figure and, if the bar has a target, the figure
/// as a share of it. A mistake in the target is told as one in the target.
fn bar(
    book: &Book,
    locale: &impl Locale,
    request: &Request,
    target: &str,
    figure: Period,
) -> Outcome {
    let worked = match parse(&request.text, request.typed, locale)
        .and_then(|formula| work(book, locale, &formula, figure, &request.scope))
    {
        Ok(worked) => worked,
        Err(error) => return Outcome::Mistake(mistake(book, locale, &request.text, &error, false)),
    };
    if worked.filter.nothing {
        return Outcome::Nothing(worked.filter);
    }
    if target.trim().is_empty() {
        // Without a target only a percent fills a bar.
        let fill = match worked.value {
            FormulaValue::Percent(percent) => Some(permille(percent.tenths())),
            _ => None,
        };
        return Outcome::Shown(shown(book, locale, worked, fill, String::new()));
    }
    let measured = match parse(target, request.typed, locale)
        .and_then(|formula| work(book, locale, &formula, figure, &request.scope))
    {
        Ok(measured) => measured,
        Err(error) => return Outcome::Mistake(mistake(book, locale, target, &error, true)),
    };
    match worked.value.fill(measured.value) {
        Ok(fill) => {
            let target_text = figure_text(book, locale, measured.value);
            Outcome::Shown(shown(
                book,
                locale,
                worked,
                Some(permille(fill.tenths())),
                target_text,
            ))
        }
        // The mistake names the target itself; no "Target:" in front.
        Err(error) => Outcome::Mistake(mistake(book, locale, target, &error, false)),
    }
}

/// Works the formula of `request` out on `book`. A formula that is empty
/// has no outcome to show; one with a mistake says where.
pub fn show(book: &Book, locale: &impl Locale, request: &Request) -> Result<Outcome, ChartsError> {
    if request.text.trim().is_empty() {
        return Ok(Outcome::Empty);
    }
    let figure = period(book, &request.period, locale.today())?;
    if let Some(target) = &request.target {
        return Ok(bar(book, locale, request, target, figure));
    }
    Ok(
        match parse(&request.text, request.typed, locale)
            .and_then(|formula| work(book, locale, &formula, figure, &request.scope))
        {
            Ok(worked) if worked.filter.nothing => Outcome::Nothing(worked.filter),
            Ok(worked) => Outcome::Shown(shown(book, locale, worked, None, String::new())),
            Err(error) => Outcome::Mistake(mistake(book, locale, &request.text, &error, false)),
        },
    )
}

/// The formula the user typed, in the form the book stores. It fails when
/// it cannot even be read as a formula (a quote that never closes, a
/// character formulas don't use): then nothing is stored, and the field
/// says why.
pub fn canonical(locale: &impl Locale, typed: &str) -> Result<String, ReportError> {
    Formula::to_canonical(typed, form(locale))
}

/// A stored formula in the form of the user's number format. One that
/// cannot be read is shown as it is stored.
pub fn users_form(form: NumberForm, stored: &str) -> String {
    Formula::to_users_form(stored, form).unwrap_or_else(|_| stored.to_owned())
}

/// A name to complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// What to type: the name as a formula writes it.
    pub insert: String,
    /// What to show: the category's path, or the group's name.
    pub label: String,
    /// Whether it is one of My groups.
    pub group: bool,
    /// `income` or `spending` for `Income.ALL` and `Spending.ALL`, whose
    /// label the app words itself (D-034); empty for a category or group.
    pub all: &'static str,
}

/// What can be completed at the cursor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completion {
    /// Where the word begins, in UTF-16 units as QML counts.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
    /// The names that fit, the ones that start with it first.
    pub names: Vec<Suggestion>,
}

/// Where the word at `cursor` (a character count) begins and ends, and what
/// has been typed of it. `None` when the cursor is not in a name: in a
/// number, in a period in double quotes, or after nothing.
fn word_at(chars: &[char], cursor: usize) -> Option<(usize, usize, String)> {
    let cursor = cursor.min(chars.len());
    let mut single: Option<usize> = None;
    let mut double = false;
    for (index, &c) in chars[..cursor].iter().enumerate() {
        match c {
            '\'' if !double => single = if single.is_some() { None } else { Some(index) },
            '"' if single.is_none() => double = !double,
            _ => {}
        }
    }
    if double {
        return None;
    }
    if let Some(open) = single {
        let typed: String = chars[open + 1..cursor].iter().collect();
        // A closing quote right after the cursor belongs to the name.
        let end = if chars.get(cursor) == Some(&'\'') {
            cursor + 1
        } else {
            cursor
        };
        return Some((open, end, typed.replace("''", "'")));
    }
    let mut start = cursor;
    while start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
        start -= 1;
    }
    // A bare name starts with a letter (D-292): a number is not one.
    if start == cursor || !chars[start].is_alphabetic() {
        return None;
    }
    Some((start, cursor, chars[start..cursor].iter().collect()))
}

fn utf16(chars: &[char], count: usize) -> usize {
    chars[..count].iter().map(|c| c.len_utf16()).sum()
}

fn fits(known: &KnownName, typed: &str) -> Option<bool> {
    let path = known.path.join(" > ").to_lowercase();
    let typed = typed.trim().to_lowercase();
    if !path.contains(&typed) {
        return None;
    }
    let last = known.path.last().map(|name| name.to_lowercase());
    Some(last.is_some_and(|name| name.starts_with(&typed)))
}

/// Whether `typed` names something in the whole book, a category of either
/// kind or a group, as the formula's own reader would find it: a name, or a
/// path written with ` > ` (B-478). The board's own list holds only the
/// categories of its dataset, so it cannot tell an income name from a typo.
pub fn name_known(book: &Book, locale: &impl Locale, typed: &str) -> bool {
    let Ok(this_month) = Period::this_month(locale.today()) else {
        return false;
    };
    let Ok(source) = Source::read(book, this_month) else {
        return false;
    };
    Formula::known_names(&source)
        .iter()
        .any(|known| fits(known, typed).is_some())
}

/// The names of the book that fit the word at `cursor` (a UTF-16 position,
/// as QML counts) in `text`, so the field can complete what is typed.
pub fn complete(book: &Book, locale: &impl Locale, text: &str, cursor: usize) -> Completion {
    let chars: Vec<char> = text.chars().collect();
    // QML counts UTF-16 units; the word is found in characters.
    let mut units = 0;
    let mut at = chars.len();
    for (index, c) in chars.iter().enumerate() {
        if units >= cursor {
            at = index;
            break;
        }
        units += c.len_utf16();
    }
    // Right after `Spending.` nothing is typed of the name yet.
    let (name_start, end, typed) = if kind_before(&chars, at).is_some() {
        (at, at, String::new())
    } else {
        match word_at(&chars, at) {
            Some(word) => word,
            None => return Completion::default(),
        }
    };
    let Ok(this_month) = Period::this_month(locale.today()) else {
        return Completion::default();
    };
    let Ok(source) = Source::read(book, this_month) else {
        return Completion::default();
    };
    // `Spending.Pe`: the kind is typed, so only that kind's names fit and
    // what is replaced starts at the kind, which stays in front.
    let kind = kind_before(&chars, name_start);
    let start = kind.map_or(name_start, |(first, _)| first);
    let side = kind.map(|(_, income)| income);
    let typed_kind: String = chars[start..name_start].iter().collect();
    let mut starting = Vec::new();
    let mut containing = Vec::new();
    for known in Formula::known_names(&source) {
        if side.is_some_and(|income| income != known.income) {
            continue;
        }
        match fits(&known, &typed) {
            Some(true) => starting.push(known),
            Some(false) => containing.push(known),
            None => {}
        }
    }
    let suggestion = |known: KnownName| {
        // A name that needs its kind carries it; any other keeps the kind
        // the user typed.
        let insert =
            if known.written.starts_with("Income.") || known.written.starts_with("Spending.") {
                known.written.clone()
            } else {
                format!("{typed_kind}{}", known.written)
            };
        Suggestion {
            label: known.path.join(" > "),
            insert,
            group: known.group,
            all: "",
        }
    };
    // After a typed kind `ALL` comes first, else after the names that start
    // like the word.
    let (first, then) = if side.is_some() {
        (all_terms(&typed, side), Vec::new())
    } else {
        (Vec::new(), all_terms(&typed, side))
    };
    let names = first
        .into_iter()
        .chain(starting.into_iter().map(&suggestion))
        .chain(then)
        .chain(containing.into_iter().map(&suggestion))
        .take(SUGGESTIONS)
        .collect();
    Completion {
        start: utf16(&chars, start),
        end: utf16(&chars, end),
        names,
    }
}

/// `Income.ALL` and `Spending.ALL` as completions: with the kind typed,
/// whenever what follows the dot could become `ALL`; without it, when the
/// kind's word is begun.
fn all_terms(typed: &str, side: Option<bool>) -> Vec<Suggestion> {
    let typed = typed.to_lowercase();
    let term = |income: bool| Suggestion {
        insert: format!("{}.ALL", if income { "Income" } else { "Spending" }),
        label: format!("{}.ALL", if income { "Income" } else { "Spending" }),
        group: false,
        all: if income { "income" } else { "spending" },
    };
    match side {
        Some(income) if "all".starts_with(&typed) => vec![term(income)],
        Some(_) => Vec::new(),
        None => [(false, "spending"), (true, "income")]
            .into_iter()
            .filter(|(_, word)| typed.chars().count() >= 2 && word.starts_with(&typed))
            .map(|(income, _)| term(income))
            .collect(),
    }
}

/// Whether the name that starts at `start` has `Income.` or `Spending.`
/// in front of it: where that kind begins and whether it is income.
fn kind_before(chars: &[char], start: usize) -> Option<(usize, bool)> {
    let start = start.min(chars.len());
    if start == 0 || chars[start - 1] != '.' {
        return None;
    }
    let mut first = start - 1;
    while first > 0 && chars[first - 1].is_alphabetic() {
        first -= 1;
    }
    let word: String = chars[first..start - 1].iter().collect();
    if word.eq_ignore_ascii_case("income") {
        Some((first, true))
    } else if word.eq_ignore_ascii_case("spending") {
        Some((first, false))
    } else {
        None
    }
}

/// A function of the list, with its arguments.
pub fn functions() -> impl Iterator<Item = (&'static str, &'static [&'static str])> {
    FUNCTIONS
        .iter()
        .map(|function| (function.name, function.arguments))
}

#[cfg(test)]
pub(crate) mod tests {
    use kassensturz_core::{
        Account, AccountId, AccountKind, AccountType, CurrencyCode, Date, GroupKind, GroupMember,
        Money, Split, Transaction, TransactionId,
    };

    use super::*;
    use crate::register::tests::TestLocale;

    const EUR: CurrencyCode = match CurrencyCode::new("EUR") {
        Ok(code) => code,
        Err(_) => panic!("EUR is a valid code"),
    };

    /// `TestLocale` with a decimal point, as an English number format.
    pub(crate) struct PointLocale;

    impl Locale for PointLocale {
        fn amount_format(&self, currency: CurrencyCode) -> crate::format::AmountFormat {
            let mut format = TestLocale.amount_format(currency);
            format.decimal_point = ".".into();
            format
        }
        fn decimal_point(&self) -> String {
            ".".into()
        }
        fn group_digits(&self, value: u64) -> String {
            TestLocale.group_digits(value)
        }
        fn group_separator(&self) -> String {
            ",".into()
        }
        fn short_date(&self, date: Date) -> String {
            TestLocale.short_date(date)
        }
        fn month_and_year(&self, date: Date) -> String {
            TestLocale.month_and_year(date)
        }
        fn read_date(&self, text: &str) -> Option<Date> {
            TestLocale.read_date(text)
        }
        fn today(&self) -> Date {
            TestLocale.today()
        }
    }

    fn account(
        book: &mut Book,
        name: &str,
        kind: AccountKind,
        parent: Option<AccountId>,
    ) -> AccountId {
        let id = AccountId::generate();
        book.add_account(&Account {
            id,
            name: name.into(),
            kind,
            currency: EUR,
            account_type: (kind == AccountKind::Asset).then_some(AccountType::Checking),
            parent,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        })
        .expect("account added");
        id
    }

    /// Pets (with Vet inside), Travel and a Salary, in September 2026,
    /// which is last month for `TestLocale`, and one more Pets in October.
    pub(crate) fn book() -> Book {
        let mut book = Book::create_in_memory().expect("book created");
        book.use_currency(EUR).expect("currency used");
        let checking = account(&mut book, "Checking account", AccountKind::Asset, None);
        let pets = account(&mut book, "Pets", AccountKind::Expense, None);
        let vet = account(&mut book, "Vet", AccountKind::Expense, Some(pets));
        let travel = account(&mut book, "Travel", AccountKind::Expense, None);
        let salary = account(&mut book, "Salary", AccountKind::Income, None);
        let add = |book: &mut Book, month: i8, other: AccountId, amount: i64| {
            let transaction = Transaction::new(
                TransactionId::generate(),
                Date::new(2026, month, 3).expect("a date"),
                None,
                vec![
                    Split::new(checking, Money::from_minor_units(amount, EUR)),
                    Split::new(other, Money::from_minor_units(-amount, EUR)),
                ],
            )
            .expect("balanced");
            book.add_transaction(&transaction).expect("added");
        };
        add(&mut book, 9, salary, 200_000);
        add(&mut book, 9, pets, -5_000);
        add(&mut book, 9, vet, -3_000);
        add(&mut book, 9, travel, -12_040);
        add(&mut book, 10, pets, -1_000);
        book
    }

    fn request(text: &str) -> Request {
        Request {
            period: "last-month".into(),
            text: text.into(),
            typed: true,
            target: None,
            scope: Scope::default(),
        }
    }

    fn shown(book: &Book, locale: &impl Locale, request: &Request) -> Shown {
        match show(book, locale, request).expect("a request") {
            Outcome::Shown(shown) => shown,
            other => panic!("{request:?} gave {other:?}"),
        }
    }

    fn mistake_of(book: &Book, locale: &impl Locale, request: &Request) -> Mistake {
        match show(book, locale, request).expect("a request") {
            Outcome::Mistake(mistake) => mistake,
            other => panic!("{request:?} gave {other:?}"),
        }
    }

    fn param<'a>(mistake: &'a Mistake, name: &str) -> Option<&'a str> {
        mistake
            .error
            .params
            .iter()
            .find(|(found, _)| *found == name)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn a_formula_is_worked_out_as_text_with_what_it_counted() {
        let book = book();
        let pets = shown(&book, &TestLocale, &request("=Pets"));
        // Pets holds Vet; Vet is not counted twice.
        assert_eq!(
            (pets.kind, pets.value.as_str(), pets.currency.as_str()),
            ("amount", "80,00 €", "EUR")
        );
        assert_eq!(pets.exact_value, "80,00 €");
        assert!(!pets.negative);
        assert_eq!(pets.permille, None);
        assert_eq!(pets.counted.len(), 1);
        let line = &pets.counted[0];
        assert_eq!(line.name, "Pets");
        assert_eq!(line.inside, ["Vet"]);
        assert_eq!(line.inside_more, 0);
        assert!(line.own_period);

        let left = shown(&book, &TestLocale, &request("=Pets - Travel"));
        assert_eq!(left.value, "-40,40 €");
        assert!(left.negative);
        let names: Vec<&str> = left.counted.iter().map(|line| line.name.as_str()).collect();
        assert_eq!(names, ["Pets", "Travel"]);

        let share = shown(&book, &TestLocale, &request("=PERCENT_OF(Pets; Salary)"));
        assert_eq!((share.kind, share.value.as_str()), ("percent", "4,0 %"));
        let plain = shown(&book, &TestLocale, &request("=COUNT(Pets) / 4"));
        assert_eq!((plain.kind, plain.value.as_str()), ("number", "0,5"));
        // The stored form reads the same figure.
        let mut stored = request("=PERCENT_OF(Pets; Salary)");
        stored.typed = false;
        assert_eq!(shown(&book, &TestLocale, &stored).value, "4,0 %");
    }

    /// [`book`] with a planned payment of 12.50 out of the checking account,
    /// due on Monday 26 October 2026, a week after the test's today.
    pub(crate) fn book_with_a_plan() -> Book {
        let mut book = book();
        let checking = book
            .accounts(false)
            .expect("accounts")
            .into_iter()
            .find(|account| account.name == "Checking account")
            .expect("the checking account")
            .id;
        let due = Date::new(2026, 10, 26).expect("a date");
        book.add_schedule(&kassensturz_store::NewSchedule {
            name: "Phone".into(),
            account: checking,
            amount: Money::from_minor_units(-1_250, EUR),
            tolerance: Money::zero(EUR),
            category: None,
            party_iban: None,
            party_name: None,
            unit: kassensturz_core::ScheduleUnit::Month,
            every: 1,
            anchor: due,
            track_from: due,
            ends_on: None,
        })
        .expect("a plan");
        book
    }

    #[test]
    fn a_figure_of_the_plans_is_worked_out_and_says_what_it_counts() {
        // D-826: the plans count from today on, and the line next to the
        // result names the figure, with its last day, for the app's words.
        let book = book_with_a_plan();
        let mut asked = request("=Plans.OUT_DUE");
        asked.period = "this-month".into();
        let due = shown(&book, &TestLocale, &asked);
        assert_eq!((due.kind, due.value.as_str()), ("amount", "12,50 €"));
        assert_eq!(due.counted.len(), 1);
        let line = &due.counted[0];
        assert_eq!(line.all, "plans-out-due");
        assert_eq!(line.name, "");
        assert_eq!(line.last_day, "2026-10-31");
        for (text, word) in [
            ("=Plans.IN_DUE", "plans-in-due"),
            ("=Plans.OUT_OVERDUE", "plans-out-overdue"),
            ("=Plans.IN_OVERDUE", "plans-in-overdue"),
        ] {
            let mut asked = request(text);
            asked.period = "this-month".into();
            let none = shown(&book, &TestLocale, &asked);
            assert_eq!(none.value, "0,00 €", "{text}");
            assert_eq!(none.counted[0].all, word, "{text}");
        }
        // Last month is over: nothing in it is still to come.
        assert_eq!(
            shown(&book, &TestLocale, &request("=Plans.OUT_DUE")).value,
            "0,00 €"
        );
    }

    #[test]
    fn a_name_that_counts_another_month_says_which() {
        let book = book();
        let october = shown(
            &book,
            &TestLocale,
            &request("=Pets@2026-10 + Travel@2026-09-01..2026-09-15"),
        );
        let lines: Vec<(&str, bool, &str)> = october
            .counted
            .iter()
            .map(|line| (line.name.as_str(), line.own_period, line.month.as_str()))
            .collect();
        assert_eq!(
            lines,
            [("Pets", false, "October 2026"), ("Travel", false, "")]
        );
        assert_eq!(october.counted[1].first_day, "2026-09-01");
        assert_eq!(october.counted[1].last_day, "2026-09-15");
    }

    #[test]
    fn the_user_types_in_the_form_of_their_number_format() {
        let book = book();
        // A decimal comma separates arguments with ;, a decimal point with ,.
        assert_eq!(
            shown(&book, &TestLocale, &request("=ROUND(Pets / 3; 1)")).value,
            "26,70 €"
        );
        assert_eq!(
            shown(&book, &PointLocale, &request("=ROUND(Pets / 3, 1)")).value,
            "26.70 €"
        );
        // ; is accepted in every number format (D-295).
        assert_eq!(
            shown(&book, &PointLocale, &request("=ROUND(Pets / 3; 1)")).value,
            "26.70 €"
        );
        assert_eq!(
            shown(&book, &TestLocale, &request("=Pets * 1,5")).value,
            "120,00 €"
        );
        // The comma in a call of the decimal-comma form is a mistake that
        // says which separator to use.
        let wrong = mistake_of(&book, &TestLocale, &request("=SUM(Pets, Travel)"));
        assert_eq!(wrong.error.code, "report.formula-syntax");
        assert_eq!(param(&wrong, "separator"), Some(";"));
        assert_eq!(param(&wrong, "decimal"), Some(","));
        let wrong = mistake_of(&book, &PointLocale, &request("=Pets * 1,5"));
        assert_eq!(param(&wrong, "separator"), Some(","));
        assert_eq!(param(&wrong, "decimal"), Some("."));
        // What is stored does not depend on the form.
        assert_eq!(
            canonical(&TestLocale, "=ROUND(Pets * 1,5; 2)")
                .as_deref()
                .ok(),
            Some("=ROUND(Pets * 1.5; 2)")
        );
        assert_eq!(
            canonical(&PointLocale, "=ROUND(Pets * 1.5, 2)")
                .as_deref()
                .ok(),
            Some("=ROUND(Pets * 1.5; 2)")
        );
        assert_eq!(
            users_form(form(&TestLocale), "=ROUND(Pets * 1.5; 2)"),
            "=ROUND(Pets * 1,5; 2)"
        );
        assert_eq!(
            users_form(form(&PointLocale), "=ROUND(Pets * 1.5; 2)"),
            "=ROUND(Pets * 1.5, 2)"
        );
    }

    #[test]
    fn a_mistake_is_a_code_with_the_place_marked() {
        let book = book();
        let unknown = mistake_of(&book, &TestLocale, &request("=Pets - Nothing"));
        assert_eq!(unknown.error.code, "report.formula-unknown-name");
        assert_eq!(param(&unknown, "position"), Some("9"));
        assert_eq!(param(&unknown, "name"), Some("Nothing"));
        assert_eq!(
            (unknown.before.as_str(), unknown.after.as_str()),
            ("=Pets - ", "Nothing")
        );
        let missing = mistake_of(&book, &TestLocale, &request("=Pets -"));
        assert_eq!(missing.error.code, "report.formula-syntax");
        assert_eq!(param(&missing, "reason"), Some("expected-value"));
        let divided = mistake_of(&book, &TestLocale, &request("=Pets / (Salary - Salary)"));
        assert_eq!(divided.error.code, "report.formula-no-value");
        // Long formulas show a stretch around the place, not the whole.
        let long = format!("={}Nothing", "1 + ".repeat(20));
        let far = mistake_of(&book, &TestLocale, &request(&long));
        assert!(far.before.starts_with('…') && far.before.chars().count() <= 25);
        assert!(far.after.starts_with("Nothing"));
        // Over a limit there is no place.
        let big = mistake_of(
            &book,
            &TestLocale,
            &request(&format!("={}", "1+".repeat(600))),
        );
        assert_eq!(big.error.code, "report.formula-too-big");
        assert_eq!((big.before.as_str(), big.after.as_str()), ("", ""));
    }

    #[test]
    fn nothing_is_asked_of_an_empty_formula_or_a_bad_period() {
        let book = book();
        assert_eq!(
            show(&book, &TestLocale, &request("  ")).expect("a request"),
            Outcome::Empty
        );
        let mut bad = request("=Pets");
        bad.period = "yesterday".into();
        assert!(show(&book, &TestLocale, &bad).is_err());
    }

    #[test]
    fn a_bar_is_filled_by_a_percent_or_by_the_figure_over_its_target() {
        let book = book();
        let bar = |text: &str, target: &str| Request {
            typed: false,
            target: Some(target.into()),
            scope: Scope::default(),
            ..request(text)
        };
        // A percent fills the bar as it is: 4,0 % is 40 per-mille.
        let percent = shown(&book, &TestLocale, &bar("=PERCENT_OF(Pets; Salary)", ""));
        assert_eq!(percent.permille, Some(40));
        assert_eq!(percent.target, "");
        // An amount alone fills nothing.
        let amount = shown(&book, &TestLocale, &bar("=Pets", ""));
        assert_eq!(amount.permille, None);
        // With a target, 80,00 of 200,00 is 40 %.
        let measured = shown(&book, &TestLocale, &bar("=Pets", "=Salary / 10"));
        assert_eq!(measured.value, "80,00 €");
        assert_eq!(measured.permille, Some(400));
        assert_eq!(measured.target, "200,00 €");
        // Over the target the bar is full and the figure says more.
        let over = shown(&book, &TestLocale, &bar("=Salary", "=Pets"));
        assert_eq!(over.permille, Some(1000));
        assert_eq!(over.value, "2000,00 €");
        // Below zero the bar is empty.
        let below = shown(&book, &TestLocale, &bar("=Pets - Travel", "=Salary / 10"));
        assert_eq!(below.permille, Some(0));
        assert!(below.negative);
    }

    #[test]
    fn a_bar_says_what_is_wrong_with_its_target() {
        let book = book();
        let bar = |text: &str, target: &str| Request {
            typed: false,
            target: Some(target.into()),
            scope: Scope::default(),
            ..request(text)
        };
        let kinds = mistake_of(&book, &TestLocale, &bar("=Pets", "=400"));
        assert_eq!(kinds.error.code, "report.formula-target");
        assert_eq!(param(&kinds, "reason"), Some("kinds"));
        assert_eq!(param(&kinds, "target"), None);
        let zero = mistake_of(&book, &TestLocale, &bar("=Pets", "=Salary - Salary"));
        assert_eq!(param(&zero, "reason"), Some("zero"));
        // A mistake in the target is told as one in the target.
        let nothing = mistake_of(&book, &TestLocale, &bar("=Pets", "=Nothing"));
        assert_eq!(nothing.error.code, "report.formula-unknown-name");
        assert_eq!(param(&nothing, "target"), Some("yes"));
        assert_eq!(nothing.after, "Nothing");
        // A mistake in the formula is not.
        let formula = mistake_of(&book, &TestLocale, &bar("=Nothing", "=Pets"));
        assert_eq!(param(&formula, "target"), None);
    }

    fn names(completion: &Completion) -> Vec<&str> {
        completion
            .names
            .iter()
            .map(|name| name.insert.as_str())
            .collect()
    }

    #[test]
    fn names_that_fit_the_word_at_the_cursor_complete_it() {
        let mut book = book();
        let pets = book
            .categories()
            .expect("categories")
            .into_iter()
            .find(|entry| entry.path == ["Pets"])
            .expect("Pets")
            .category
            .id;
        book.add_category_group(
            "Pet things",
            GroupKind::Expense,
            &[GroupMember::Category(pets)],
        )
        .expect("group added");
        let at = |text: &str| complete(&book, &TestLocale, text, text.encode_utf16().count());
        let pe = at("=Pe");
        // Those that start with the word first, the groups before the
        // categories; the group has a space, so it is written in quotes.
        // Vet is found by its path, Pets > Vet.
        assert_eq!(names(&pe), ["'Pet things'", "Pets", "Vet"]);
        assert_eq!((pe.start, pe.end), (1, 3));
        assert!(pe.names[0].group && !pe.names[1].group);
        // A name is found anywhere in its path.
        // Vet starts with the word, Travel only holds it.
        assert_eq!(names(&at("=ve")), ["Vet", "Travel"]);
        assert_eq!(at("=ve").names[0].label, "Pets > Vet");
        // Typing in the middle of a formula completes the word at the cursor.
        let text = "=Pe - Travel";
        let middle = complete(&book, &TestLocale, text, 3);
        assert_eq!(names(&middle), ["'Pet things'", "Pets", "Vet"]);
        assert_eq!((middle.start, middle.end), (1, 3));
        // In single quotes the quote is part of what is replaced.
        let quoted = at("=SUM(Pets; 'Pet t");
        assert_eq!(names(&quoted), ["'Pet things'"]);
        assert_eq!((quoted.start, quoted.end), (11, 17));
        let closed = complete(&book, &TestLocale, "='Pet t' + 1", 7);
        assert_eq!((closed.start, closed.end), (1, 8));
        // Nothing is offered in a number, after nothing, or in the double
        // quotes of a period.
        assert!(at("=12").names.is_empty());
        assert!(at("=1.5").names.is_empty());
        assert!(at("=").names.is_empty());
        assert!(at("=Pets@\"last mo").names.is_empty());
        assert!(at("=Pets + ").names.is_empty());
        assert!(at("=Zzz").names.is_empty());
        // At most six, and a cursor past the end is the end.
        assert!(complete(&book, &TestLocale, "=e", 500).names.len() <= SUGGESTIONS);
    }

    #[test]
    fn positions_are_counted_the_way_qml_counts_them() {
        let mut book = book();
        // A name with a character outside the first plane takes two UTF-16
        // units in QML.
        let id = AccountId::generate();
        book.add_account(&Account {
            id,
            name: "🐟 food".into(),
            kind: AccountKind::Expense,
            currency: EUR,
            account_type: None,
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        })
        .expect("account added");
        let text = "='🐟 fo";
        let units = text.encode_utf16().count();
        assert_eq!(units, 7);
        let completion = complete(&book, &TestLocale, text, units);
        assert_eq!(names(&completion), ["'🐟 food'"]);
        assert_eq!((completion.start, completion.end), (1, 7));
        // A cursor in the middle of a pair counts as after the character.
        let middle = complete(&book, &TestLocale, text, 3);
        assert_eq!((middle.start, middle.end), (1, 4));
    }

    #[test]
    fn the_function_list_has_every_function_once() {
        let listed: Vec<&str> = functions().map(|(name, _)| name).collect();
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), listed.len());
        assert_eq!(listed.len(), 18);
        assert_eq!(listed[0], "SUM");
        assert_eq!(number_form(&TestLocale).separator, ";");
        assert_eq!(number_form(&PointLocale).separator, ",");
    }

    #[test]
    fn plain_numbers_are_written_in_the_users_format() {
        let book = book();
        let number = |text: &str| shown(&book, &TestLocale, &request(text)).value;
        assert_eq!(number("=12"), "12");
        assert_eq!(number("=12,5"), "12,5");
        assert_eq!(number("=12,25"), "12,25");
        assert_eq!(number("=-0,05"), "-0,05");
        assert_eq!(number("=0"), "0");
        assert_eq!(
            shown(&book, &PointLocale, &request("=1234.5")).value,
            "1234.5"
        );
    }

    #[test]
    fn an_income_and_a_spending_category_of_one_name_are_told_apart_by_their_kind() {
        let mut book = book();
        account(&mut book, "Pets", AccountKind::Income, None);
        let unclear = mistake_of(&book, &TestLocale, &request("=Pets"));
        assert_eq!(unclear.error.code, "report.formula-ambiguous-name");
        assert_eq!(param(&unclear, "by"), Some("kind"));
        assert_eq!(
            param(&unclear, "paths"),
            Some("Income.'Pets', Spending.'Pets'")
        );
        let spent = shown(&book, &TestLocale, &request("=Spending.Pets"));
        assert_eq!(spent.value, "80,00 €");
        let earned = shown(&book, &TestLocale, &request("=Income.Pets"));
        assert_eq!(earned.value, "0,00 €");
        // A name of the other kind is unknown, said with its kind.
        let other = mistake_of(&book, &TestLocale, &request("=Spending.Salary"));
        assert_eq!(other.error.code, "report.formula-unknown-name");
        assert_eq!(param(&other, "name"), Some("Spending.Salary"));
        // A word that is no kind says so.
        let unknown = mistake_of(&book, &TestLocale, &request("=Food.Pets"));
        assert_eq!(unknown.error.code, "report.formula-syntax");
        assert_eq!(param(&unknown, "reason"), Some("unknown-kind"));
    }

    #[test]
    fn all_spending_and_all_income_are_lines_of_their_own() {
        let book = book();
        let spending = shown(&book, &TestLocale, &request("=Spending.ALL"));
        assert_eq!(spending.value, "200,40 €");
        assert_eq!(spending.counted.len(), 1);
        let line = &spending.counted[0];
        assert_eq!((line.name.as_str(), line.all), ("", "spending"));
        assert!(line.inside.is_empty() && line.own_period);
        let both = shown(&book, &TestLocale, &request("=Income.ALL - Spending.ALL"));
        assert_eq!(both.value, "1799,60 €");
        let all: Vec<&str> = both.counted.iter().map(|line| line.all).collect();
        assert_eq!(all, ["income", "spending"]);
        // A category is no "all".
        let pets = shown(&book, &TestLocale, &request("=Pets"));
        assert_eq!(pets.counted[0].all, "");
    }

    #[test]
    fn the_kind_typed_in_front_stays_and_narrows_what_is_offered() {
        let mut book = book();
        account(&mut book, "Pets", AccountKind::Income, None);
        let at = |text: &str| complete(&book, &TestLocale, text, text.encode_utf16().count());
        // The kind is replaced with the name, so it is written once.
        let kinded = at("=Spending.Pe");
        assert_eq!(names(&kinded), ["Spending.Pets", "Spending.Vet"]);
        assert_eq!((kinded.start, kinded.end), (1, 12));
        let income = at("=income.pe");
        assert_eq!(names(&income), ["Income.Pets"]);
        // Right after the dot, `ALL` is offered first.
        let dotted = at("=Spending.");
        assert_eq!(dotted.names[0].insert, "Spending.ALL");
        assert_eq!(dotted.names[0].all, "spending");
        assert_eq!((dotted.start, dotted.end), (1, 10));
        assert!(
            dotted.names[1..]
                .iter()
                .all(|name| name.all.is_empty() && !name.insert.contains("Income"))
        );
        // The start of the kind's word offers `ALL`.
        let begun = at("=spen");
        assert_eq!(names(&begun), ["Spending.ALL"]);
        assert_eq!((begun.start, begun.end), (1, 5));
        // A quoted name keeps the kind too.
        let quoted = at("=Spending.'Pe");
        assert_eq!(names(&quoted)[0], "Spending.Pets");
        assert_eq!(quoted.start, 1);
        // Not a kind: a number with a decimal point, or another word.
        assert!(at("=1.").names.is_empty());
        assert!(at("=Pets.").names.is_empty());
    }

    /// The help page's examples, each with the text its line gives.
    fn help_page_lines() -> Vec<(String, String)> {
        let unquote = |line: &str, start: &str| {
            let rest = line.trim().strip_prefix(start)?;
            let inner = rest.strip_suffix('"')?;
            Some(inner.replace("\\\"", "\"").replace("\\\\", "\\"))
        };
        let page = include_str!("../qml/HelpPage.qml");
        let mut text = String::new();
        let mut lines = Vec::new();
        for line in page.lines() {
            if line.trim().starts_with("text:")
                && let Some((_, said)) = line.split_once("\", \"")
            {
                text = said.trim_end_matches("\")").into();
            }
            if let Some(example) = unquote(line, "description: \"=") {
                lines.push((text.clone(), format!("={example}")));
            }
        }
        lines
    }

    #[test]
    fn the_help_page_explains_every_function_with_an_example_that_works() {
        let mut book = book();
        let groceries = account(&mut book, "Groceries", AccountKind::Expense, None);
        account(&mut book, "Eating out", AccountKind::Expense, None);
        // Groceries in August and September, so that CHANGE has an earlier
        // figure to compare with.
        let checking = book
            .accounts(false)
            .expect("accounts")
            .into_iter()
            .find(|account| account.name == "Checking account")
            .expect("the checking account")
            .id;
        for (month, amount) in [(8, 4_000), (9, 5_000)] {
            let transaction = Transaction::new(
                TransactionId::generate(),
                Date::new(2026, month, 10).expect("a date"),
                None,
                vec![
                    Split::new(checking, Money::from_minor_units(-amount, EUR)),
                    Split::new(groceries, Money::from_minor_units(amount, EUR)),
                ],
            )
            .expect("balanced");
            book.add_transaction(&transaction).expect("added");
        }
        let lines = help_page_lines();
        // Every function of the closed list has its own line, in the list's
        // order, and its example calls it.
        let explained: Vec<&str> = lines
            .iter()
            .filter_map(|(text, _)| text.split_once(':').map(|(name, _)| name))
            .filter(|name| FUNCTIONS.iter().any(|function| function.name == *name))
            .collect();
        let names: Vec<&str> = FUNCTIONS.iter().map(|function| function.name).collect();
        assert_eq!(explained, names);
        for (text, example) in &lines {
            if let Some((name, _)) = text.split_once(':')
                && names.contains(&name)
            {
                assert!(example.contains(&format!("{name}(")), "{text}: {example}");
            }
            // Every example on the page reads and gives a figure.
            let _ = shown(&book, &TestLocale, &request(example));
        }
    }
}
