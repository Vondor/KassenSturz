// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The number check (D-052, D-188, threat T-26): every number in a model's
//! answer must be one that a function produced.
//!
//! Each result of a read function carries its [`Figures`]: its amounts
//! exactly, its counts, and every number in its texts. The chat collects
//! them over a conversation, and [`check_numbers`] lists every number of an
//! answer that isn't among them, so the answer can say so (M5.4). A number
//! is compared by its value, and an answer may write it the
//! way the user's language does: `1234.5`, `1,234.50`, `1.234,50` and
//! `1 234,50` are all the same figure. Where a number can be read two ways,
//! such as `1.234` (one thousand two hundred thirty-four, or one point two
//! three four), it passes if either reading is a known figure.
//!
//! Not checked, because they aren't figures: dates (`2026-10-25`,
//! `25.10.2026`, `25 October`, `Oct 25th`), times (`14:30`), a year on its
//! own (`2026`, without a currency next to it), ordinals (`3rd`) and digits
//! that are part of a word or a name (`M5`, `A4`, `3D`).
//!
//! The sign (D-574, M6-B133): a number the answer writes with a minus or a
//! plus right before it (`-500`, `−53,20`, `-€12`, `+5`) passes only if a
//! function produced that value with that sign, so `-500 EUR` for a book's
//! +500 EUR is flagged. A number written without a sign passes for either
//! sign, because an answer says "you spent 500 EUR" for an amount booked as
//! -500. A minus after a letter or a digit is a dash (`Shop-24`, `100-200`),
//! not a sign. Known limits, as D-188 records: a sign said in words ("you
//! gained 120" for -120) isn't checked, and numbers written as words
//! ("twelve") aren't seen.
//!
//! A part of a total (#850): what is booked to a parent category itself,
//! without its subcategories, is a real figure but never the category's
//! total, and models quoted it as that. Such a figure passes only when the
//! same answer also names the total it is a part of ("Food: 5,313.81, of
//! which 1,786.37 on Food itself"); named alone, it is flagged like a
//! figure no function produced. The check can't read what the answer says
//! about the number, only whether the total stands next to it.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kassensturz_core::{CurrencyCode, Money};
use regex::Regex;

/// The most digits a number can have to be compared: what fits a `u128`.
const MAX_DIGITS: usize = 38;

/// A number's value without its sign: `digits` × 10^−`scale`, with no
/// zero at the end after the decimal mark, so `12.50` and `12.5` are equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Exact {
    digits: u128,
    scale: u8,
}

impl Exact {
    fn new(mut digits: u128, mut scale: u8) -> Self {
        while scale > 0 && digits.is_multiple_of(10) {
            digits /= 10;
            scale -= 1;
        }
        Self { digits, scale }
    }

    /// The number with the whole part `whole` and the part after the decimal
    /// mark `fraction`, both ASCII digits; `None` if it has too many digits.
    fn read(whole: &str, fraction: &str) -> Option<Self> {
        if whole.len() + fraction.len() > MAX_DIGITS {
            return None;
        }
        let digits = format!("{whole}{fraction}").parse().ok()?;
        Some(Self::new(digits, u8::try_from(fraction.len()).ok()?))
    }
}

/// What a figure is in the book (D-952): the kind of figure, the account,
/// category, payee or budget it belongs to, and the days it covers. The
/// figure itself is never changed; this only says what it is, worked out
/// from the same result the figure came from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FigureLabel {
    /// What kind of figure it is.
    pub kind: LabelKind,
    /// The account, category, payee or budget, empty when the figure is
    /// about everything (all accounts, all categories).
    pub name: String,
    /// The first day it covers, `YYYY-MM-DD` (ISO 8601); empty if it has
    /// no period.
    pub from: String,
    /// The last day it covers, the same as `from` for one day.
    pub to: String,
}

/// The kinds of figure a label names (D-952). The app turns each into a
/// translated phrase; the names here are fixed codes, never text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabelKind {
    /// What an account holds on a day.
    AccountBalance,
    /// What an account's entries dated after today add.
    AccountAfterToday,
    /// All accounts of one currency added up.
    AccountsTogether,
    /// All money that came in during a period.
    MoneyIn,
    /// All money that went out during a period.
    MoneyOut,
    /// What is left (money in minus money out) in a period.
    MoneyLeft,
    /// What a category holds in a period, with everything inside it.
    CategoryTotal,
    /// What booked to a category itself holds in a period.
    CategoryOwn,
    /// What was paid to or received from a payee in a period.
    PayeeTotal,
    /// What a budget has available in its current period.
    BudgetAvailable,
    /// What a budget spent in its current period.
    BudgetSpent,
    /// What a budget has left in its current period.
    BudgetLeft,
    /// An amount a function gave from the book that has no closer label,
    /// such as a transaction's amount or what entries after today add for
    /// all accounts together (#1513): it still says it is from the book.
    FromBook,
}

impl LabelKind {
    /// The fixed code QML reads.
    pub fn code(self) -> &'static str {
        match self {
            Self::AccountBalance => "account-balance",
            Self::AccountAfterToday => "account-after-today",
            Self::AccountsTogether => "accounts-together",
            Self::MoneyIn => "money-in",
            Self::MoneyOut => "money-out",
            Self::MoneyLeft => "money-left",
            Self::CategoryTotal => "category-total",
            Self::CategoryOwn => "category-own",
            Self::PayeeTotal => "payee-total",
            Self::BudgetAvailable => "budget-available",
            Self::BudgetSpent => "budget-spent",
            Self::BudgetLeft => "budget-left",
            Self::FromBook => "from-book",
        }
    }
}

/// The most labels kept for one value: the same number can be two things.
const MAX_LABELS_PER_VALUE: usize = 3;
/// The longest name a label keeps, in characters.
const MAX_LABEL_NAME: usize = 60;

/// A number in an answer that came from code, with what it is (D-952).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Labelled {
    /// The number as the answer wrote it, without its sign.
    pub text: String,
    /// What it can be in the book, at most three.
    pub labels: Vec<FigureLabel>,
}

/// The figures that functions produced, which an answer may name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Figures {
    /// What a value is in the book (D-952), by value without its sign.
    /// It never decides what passes.
    labels: HashMap<Exact, Vec<FigureLabel>>,
    /// Their values, without the sign.
    values: HashSet<Exact>,
    /// The values of amounts that functions gave, without the sign: these
    /// get [`LabelKind::FromBook`] when nothing names them more closely
    /// (#1513). Counts and numbers in texts are not here.
    amounts: HashSet<Exact>,
    /// Their values with whether they are below zero. Zero, counts and
    /// numbers in texts are here with both signs.
    signed: HashSet<(Exact, bool)>,
    /// Numbers as they were written in a text, e.g. `0.261025.1`, which
    /// pass when an answer writes them the same way.
    written: HashSet<String>,
    /// Parts of a total (#850), with whether they are below zero as in
    /// `signed`, each with the values of the totals they are a part of.
    parts: HashMap<(Exact, bool), HashSet<Exact>>,
}

impl Figures {
    /// No figures.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty() && self.written.is_empty() && self.parts.is_empty()
    }

    /// Notes what the money added with the same `amount` and `minor_digits`
    /// is in the book (D-952). The figure itself is unchanged.
    pub fn label_money(&mut self, amount: Money, minor_digits: u8, label: FigureLabel) {
        // Zero is every empty thing at once: a label would say nothing.
        if amount.minor_units() == 0 {
            return;
        }
        let value = Exact::new(
            u128::from(amount.minor_units().unsigned_abs()),
            minor_digits,
        );
        let mut label = label;
        label.name = label.name.chars().take(MAX_LABEL_NAME).collect();
        let labels = self.labels.entry(value).or_default();
        if labels.len() < MAX_LABELS_PER_VALUE && !labels.contains(&label) {
            labels.push(label);
        }
    }

    /// `amount`, in a currency with `minor_digits` decimal places.
    pub fn add_money(&mut self, amount: Money, minor_digits: u8) {
        self.add_decimal(amount.minor_units(), minor_digits);
        if amount.minor_units() != 0 {
            self.amounts.insert(Exact::new(
                u128::from(amount.minor_units().unsigned_abs()),
                minor_digits,
            ));
        }
    }

    /// The number `units` × 10^−`scale` with its sign, e.g. a percent
    /// KassenSturz worked out to one place (D-685): 234 and 1 is 23.4.
    pub fn add_decimal(&mut self, units: i64, scale: u8) {
        let value = Exact::new(u128::from(units.unsigned_abs()), scale);
        self.values.insert(value);
        if units == 0 {
            self.add_both_signs(value);
        } else {
            self.signed.insert((value, units < 0));
        }
    }

    /// `part`, a part of `total` that is never quoted as the total, such as
    /// what is booked to a parent category itself (#850), both in a
    /// currency with `minor_digits` decimal places. It passes only in an
    /// answer that also names `total`.
    pub fn add_part_of(&mut self, part: Money, total: Money, minor_digits: u8) {
        let units = part.minor_units();
        let value = Exact::new(u128::from(units.unsigned_abs()), minor_digits);
        let total = Exact::new(u128::from(total.minor_units().unsigned_abs()), minor_digits);
        let signs: &[bool] = match units {
            0 => &[false, true],
            _ if units < 0 => &[true],
            _ => &[false],
        };
        for &below in signs {
            self.parts.entry((value, below)).or_default().insert(total);
        }
    }

    /// A count, such as how many transactions a search found.
    pub fn add_count(&mut self, count: u64) {
        let value = Exact::new(u128::from(count), 0);
        self.values.insert(value);
        self.signed.insert((value, false));
        if count == 0 {
            self.signed.insert((value, true));
        }
    }

    /// `value` known with either sign: zero, or a number in a text, whose
    /// dash may be a sign or not.
    fn add_both_signs(&mut self, value: Exact) {
        self.signed.insert((value, false));
        self.signed.insert((value, true));
    }

    /// Every number in `text`, in every way it can be read. For text the
    /// model got from a function (a payee such as "Shop 24") or from the
    /// user and the app (the user's question, the build's version).
    pub fn add_text(&mut self, text: &str) {
        for number in numbers(text) {
            for value in number.values {
                self.values.insert(value);
                self.add_both_signs(value);
            }
            self.written.insert(number.written.to_owned());
        }
    }

    /// Adds the figures of `other`, e.g. of the next result in a chat.
    pub fn extend(&mut self, other: &Self) {
        self.values.extend(other.values.iter().copied());
        self.amounts.extend(other.amounts.iter().copied());
        self.signed.extend(other.signed.iter().copied());
        self.written.extend(other.written.iter().cloned());
        for (value, labels) in &other.labels {
            let mine = self.labels.entry(*value).or_default();
            for label in labels {
                if mine.len() < MAX_LABELS_PER_VALUE && !mine.contains(label) {
                    mine.push(label.clone());
                }
            }
        }
        for (part, totals) in &other.parts {
            self.parts
                .entry(*part)
                .or_default()
                .extend(totals.iter().copied());
        }
    }

    /// Whether `number` is a known figure, or a part of a total (#850) of
    /// which the answer also names the total: `named` holds every value
    /// the answer's numbers can be read as.
    fn knows(&self, number: &Number<'_>, named: &HashSet<Exact>) -> bool {
        number.values.iter().any(|&value| match number.sign {
            Sign::None => self.values.contains(&value),
            Sign::Minus => self.signed.contains(&(value, true)),
            Sign::Plus => self.signed.contains(&(value, false)),
        }) || self.written.contains(number.written)
            || self.knows_as_part(number, named)
    }

    fn knows_as_part(&self, number: &Number<'_>, named: &HashSet<Exact>) -> bool {
        let signs: &[bool] = match number.sign {
            Sign::None => &[false, true],
            Sign::Minus => &[true],
            Sign::Plus => &[false],
        };
        number.values.iter().any(|&value| {
            signs.iter().any(|&below| {
                self.parts
                    .get(&(value, below))
                    .is_some_and(|totals| totals.iter().any(|total| named.contains(total)))
            })
        })
    }
}

/// A number in an answer that no function produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unverified {
    /// The number as the answer wrote it, without its sign.
    pub text: String,
    /// Where it starts in the answer, in bytes.
    pub start: usize,
    /// Where it ends in the answer, in bytes.
    pub end: usize,
}

/// Every number in `answer` that isn't among `known`, in the order they
/// appear. An empty list means every figure in the answer came from code.
pub fn check_numbers(answer: &str, known: &Figures) -> Vec<Unverified> {
    let numbers = numbers(answer);
    let named: HashSet<Exact> = numbers
        .iter()
        .flat_map(|number| number.values.iter().copied())
        .collect();
    numbers
        .into_iter()
        .filter(|number| !known.knows(number, &named))
        .map(|number| Unverified {
            text: number.written.to_owned(),
            start: number.start,
            end: number.end,
        })
        .collect()
}

/// What each number in `answer` that came from code is in the book, in the
/// order they appear, each number once (D-952). An amount from a function
/// that nothing names more closely says it is from the book
/// ([`LabelKind::FromBook`], #1513). Numbers that are not among `known`
/// ([`check_numbers`] names those), counts, dates and numbers from texts
/// are left out. A label says what the figure is; it never decides whether
/// a figure passes.
pub fn label_numbers(answer: &str, known: &Figures) -> Vec<Labelled> {
    let numbers = numbers(answer);
    let named: HashSet<Exact> = numbers
        .iter()
        .flat_map(|number| number.values.iter().copied())
        .collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for number in &numbers {
        if !known.knows(number, &named) || !seen.insert(number.written) {
            continue;
        }
        let mut labels: Vec<FigureLabel> = Vec::new();
        for value in &number.values {
            for label in known.labels.get(value).into_iter().flatten() {
                if labels.len() < MAX_LABELS_PER_VALUE && !labels.contains(label) {
                    labels.push(label.clone());
                }
            }
        }
        if labels.is_empty()
            && number
                .values
                .iter()
                .any(|value| known.amounts.contains(value))
        {
            labels.push(FigureLabel {
                kind: LabelKind::FromBook,
                name: String::new(),
                from: String::new(),
                to: String::new(),
            });
        }
        if !labels.is_empty() {
            out.push(Labelled {
                text: number.written.to_owned(),
                labels,
            });
        }
    }
    out
}

/// The sign an answer writes right before a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sign {
    None,
    Minus,
    Plus,
}

/// The sign written right before the number that starts at `first`: a
/// minus or plus directly before its digits, or before a currency sign
/// directly before them (`-€12`), when no letter or digit stands before it
/// (`Shop-24` and `100-200` are dashes).
fn sign_before(chars: &[(usize, char)], first: usize) -> Sign {
    let mut index = first;
    if index > 0 && CURRENCY_SIGNS.contains(&chars[index - 1].1) {
        index -= 1;
    }
    if index == 0 {
        return Sign::None;
    }
    let sign = match chars[index - 1].1 {
        '-' | '−' | '–' => Sign::Minus,
        '+' => Sign::Plus,
        _ => return Sign::None,
    };
    if index >= 2 && is_word(chars[index - 2].1) {
        return Sign::None;
    }
    sign
}

/// A number found in a text.
#[derive(Debug)]
struct Number<'a> {
    written: &'a str,
    /// The sign written before it.
    sign: Sign,
    start: usize,
    end: usize,
    /// Every value it can be read as; none if it can't be read as one, like
    /// `1.2.3`, which then passes only if written the same way before.
    values: Vec<Exact>,
}

const MONTHS: &str = "january|jan|february|feb|march|mar|april|apr|may|june|jun|july|jul|\
                      august|aug|september|sept|sep|october|oct|november|nov|december|dec|\
                      januar|februar|märz|mai|juni|juli|oktober|okt|dezember|dez";

/// Dates and times, which aren't figures.
static NOT_FIGURES: LazyLock<Regex> = LazyLock::new(|| {
    let patterns = [
        // 2026-10-25, 2026/10/25
        r"\b\d{4}[-/]\d{1,2}[-/]\d{1,2}\b".to_owned(),
        // 25.10.2026, 10/25/2026, 25-10-26, 25.10.
        r"\b\d{1,2}[./-]\d{1,2}[./-](?:\d{2}|\d{4})\b".to_owned(),
        // Only a real day and month: "spending 90.76." at the end of a
        // sentence is an amount, which went unchecked as a date (#1513).
        r"\b(?:0?[1-9]|[12]\d|3[01])\.(?:0?[1-9]|1[0-2])\.(?:\s|$)".to_owned(),
        // 14:30, 14:30:05
        r"\b\d{1,2}:\d{2}(?::\d{2})?\b".to_owned(),
        // The 1. or 2) that numbers a line of a list
        r"(?m:^)[ \t]*\d{1,2}[.)][ \t]".to_owned(),
        // 25 October, 25. Oktober, 3rd of May
        format!(r"(?i)\b\d{{1,2}}(?:st|nd|rd|th)?\.?\s+(?:of\s+)?(?:{MONTHS})\b"),
        // October 25, Oct 25th
        format!(r"(?i)\b(?:{MONTHS})\.?\s+\d{{1,2}}(?:st|nd|rd|th)?\b"),
    ];
    Regex::new(&patterns.join("|")).expect("valid patterns")
});

/// Currency signs that make a number next to them money, not a year.
const CURRENCY_SIGNS: [char; 6] = ['€', '$', '£', '¥', '₣', '¤'];

/// Whether `c` is part of a word: a digit next to it is part of a name.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Characters that group digits in thousands but never mark decimals.
fn groups_only(c: char) -> bool {
    matches!(c, ' ' | '\u{00A0}' | '\u{202F}' | '\'' | '’')
}

/// Whether the letters `word` are an ISO 4217 code, as in `12 EUR`.
fn is_currency_code(word: &str) -> bool {
    word.len() == 3
        && word.chars().all(|c| c.is_ascii_uppercase())
        && CurrencyCode::new(word).is_ok()
}

/// The numbers in `text` that may be figures.
fn numbers(text: &str) -> Vec<Number<'_>> {
    let skipped: Vec<(usize, usize)> = NOT_FIGURES
        .find_iter(text)
        .map(|found| (found.start(), found.end()))
        .collect();
    let in_skipped = |at: usize| skipped.iter().any(|&(start, end)| start <= at && at < end);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |index: usize| chars.get(index).map(|&(_, c)| c);
    let offset = |index: usize| chars.get(index).map_or(text.len(), |&(offset, _)| offset);
    let digit_at = |index: usize| at(index).is_some_and(|c| c.is_ascii_digit());

    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (start, c) = chars[i];
        if !c.is_ascii_digit() || in_skipped(start) {
            i += 1;
            continue;
        }
        // Digits right after a letter belong to a name: M5, A000002.
        if i > 0 && at(i - 1).is_some_and(is_word) {
            while at(i).is_some_and(is_word) {
                i += 1;
            }
            continue;
        }
        let first = i;
        let mut groups: Vec<&str> = Vec::new();
        let mut marks: Vec<char> = Vec::new();
        let mut group_start = i;
        loop {
            while digit_at(i) {
                i += 1;
            }
            groups.push(&text[offset(group_start)..offset(i)]);
            match at(i) {
                Some(mark @ ('.' | ',')) if digit_at(i + 1) => {
                    marks.push(mark);
                    i += 1;
                    group_start = i;
                }
                Some(mark)
                    if groups_only(mark)
                        && (1..=3).all(|ahead| digit_at(i + ahead))
                        && !digit_at(i + 4) =>
                {
                    marks.push(mark);
                    i += 1;
                    group_start = i;
                }
                _ => break,
            }
        }
        let end = offset(i);
        let mut currency_after = false;
        if at(i).is_some_and(char::is_alphabetic) {
            let word_start = i;
            while at(i).is_some_and(is_word) {
                i += 1;
            }
            let word = &text[offset(word_start)..offset(i)];
            if is_currency_code(word) {
                currency_after = true;
            } else {
                // 3rd, 12abc, 3D: an ordinal or part of a name.
                continue;
            }
        }
        let written = &text[start..end];
        let year = marks.is_empty()
            && written.len() == 4
            && written
                .parse::<u16>()
                .is_ok_and(|year| (1900..=2199).contains(&year));
        if year && !currency_after && !currency_near(&chars, first, i) {
            continue;
        }
        found.push(Number {
            written,
            sign: sign_before(&chars, first),
            start,
            end,
            values: readings(&groups, &marks),
        });
    }
    found
}

/// Whether a currency sign or code stands right before the number that
/// starts at `first` or right after the one that ends before `after`,
/// with only spaces or a sign between.
fn currency_near(chars: &[(usize, char)], first: usize, after: usize) -> bool {
    let before = chars[..first]
        .iter()
        .rev()
        .map(|&(_, c)| c)
        .find(|&c| !c.is_whitespace() && !matches!(c, '-' | '−' | '+'));
    let next = chars[after..]
        .iter()
        .map(|&(_, c)| c)
        .find(|c| !c.is_whitespace());
    let word_before: String = chars[..first]
        .iter()
        .rev()
        .map(|&(_, c)| c)
        .skip_while(|c| c.is_whitespace())
        .take_while(|&c| is_word(c))
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    let word_after: String = chars[after..]
        .iter()
        .map(|&(_, c)| c)
        .skip_while(|c| c.is_whitespace())
        .take_while(|&c| is_word(c))
        .collect();
    before.is_some_and(|c| CURRENCY_SIGNS.contains(&c))
        || next.is_some_and(|c| CURRENCY_SIGNS.contains(&c))
        || is_currency_code(&word_before)
        || is_currency_code(&word_after)
}

/// Every value the digit `groups`, separated by `marks`, can be read as:
/// with the last `.` or `,` as the decimal mark and every other mark
/// grouping thousands, and with every mark grouping thousands.
fn readings(groups: &[&str], marks: &[char]) -> Vec<Exact> {
    let Some((&last, grouping)) = marks.split_last() else {
        return Exact::read(groups[0], "").into_iter().collect();
    };
    // Groups of thousands: one to three digits first, then three each, all
    // separated by the same mark.
    let thousands = |groups: &[&str], marks: &[char]| {
        groups[0].len() <= 3
            && groups[1..].iter().all(|group| group.len() == 3)
            && marks.iter().all(|&mark| mark == marks[0])
    };
    let mut values = Vec::new();
    let (whole, fraction) = groups.split_at(groups.len() - 1);
    if matches!(last, '.' | ',')
        && !grouping.contains(&last)
        && (grouping.is_empty() || thousands(whole, grouping))
        && let Some(value) = Exact::read(&whole.concat(), fraction[0])
    {
        values.push(value);
    }
    if thousands(groups, marks)
        && let Some(value) = Exact::read(&groups.concat(), "")
    {
        values.push(value);
    }
    values
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn eur(minor_units: i64) -> Money {
        Money::from_minor_units(minor_units, CurrencyCode::new("EUR").expect("a code"))
    }

    fn known(amounts: &[i64]) -> Figures {
        let mut figures = Figures::new();
        for &amount in amounts {
            figures.add_money(eur(amount), 2);
        }
        figures
    }

    fn flagged(answer: &str, known: &Figures) -> Vec<String> {
        check_numbers(answer, known)
            .into_iter()
            .map(|number| number.text)
            .collect()
    }

    fn kinds(answer: &str, known: &Figures) -> Vec<(String, Vec<LabelKind>)> {
        label_numbers(answer, known)
            .into_iter()
            .map(|number| {
                (
                    number.text,
                    number.labels.iter().map(|label| label.kind).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn an_amount_with_no_closer_label_says_it_is_from_the_book() {
        // #1513: 90.76 came from a function but had no label, so the
        // answer's list left it out and it looked unchecked.
        let mut figures = known(&[-9076]);
        figures.label_money(
            eur(-9506),
            2,
            FigureLabel {
                kind: LabelKind::AccountBalance,
                name: "Checking".to_owned(),
                from: "2026-11-30".to_owned(),
                to: "2026-11-30".to_owned(),
            },
        );
        figures.add_money(eur(-9506), 2);
        assert_eq!(
            kinds("Balance -95.06, spending 90.76.", &figures),
            [
                ("95.06".to_owned(), vec![LabelKind::AccountBalance]),
                ("90.76".to_owned(), vec![LabelKind::FromBook]),
            ]
        );
    }

    #[test]
    fn an_amount_at_the_end_of_a_sentence_is_not_a_date() {
        // #1513: "was 90.76." read as the date "25.10." reads, so it was
        // neither checked nor labelled, even when made up.
        assert_eq!(
            flagged("Your spending in November 2026 was 90.76.", &known(&[])),
            ["90.76"]
        );
        assert_eq!(flagged("It was 12.50.", &known(&[])), ["12.50"]);
        assert_eq!(
            kinds("Your spending was 90.76.", &known(&[-9076])),
            [("90.76".to_owned(), vec![LabelKind::FromBook])]
        );
        // A real day and month still reads as a date.
        assert!(flagged("Paid on 25.10. and on 1.12.", &known(&[])).is_empty());
    }

    #[test]
    fn only_amounts_get_the_label_from_the_book() {
        let mut figures = Figures::new();
        figures.add_count(12);
        figures.add_text("Shop 24");
        figures.add_money(eur(0), 2);
        // Counts, numbers in texts and zero pass but say nothing.
        assert!(flagged("12 entries at Shop 24, 0.00 left.", &figures).is_empty());
        assert!(kinds("12 entries at Shop 24, 0.00 left.", &figures).is_empty());
        // A made-up number gets no label either.
        assert!(kinds("You have 4711.08.", &known(&[100])).is_empty());
    }

    #[test]
    fn the_amounts_of_the_next_result_keep_their_label_from_the_book() {
        let mut figures = Figures::new();
        figures.extend(&known(&[12345]));
        assert_eq!(
            kinds("It was 123.45.", &figures),
            [("123.45".to_owned(), vec![LabelKind::FromBook])]
        );
    }

    #[test]
    fn the_numbers_of_a_list_are_not_figures_but_a_figure_after_them_is() {
        let known = known(&[-14850]);
        let answer =
            "The last entries:\n\n1. Insurance -148.50 EUR\n   2) Rent 30.00 EUR\n10. Food";
        // Only the 30.00 was not given by a function.
        assert_eq!(flagged(answer, &known), ["30.00"]);
        // A figure at the start of a line, not followed by a marker's dot
        // and space, is still checked; so is a sentence that starts with one.
        assert_eq!(
            flagged("100 EUR left.\n5.5 EUR more.", &known),
            ["100", "5.5"]
        );
    }

    #[test]
    fn a_part_of_a_total_passes_only_next_to_its_total() {
        // #850: Food holds 5,313.81 with its subcategories, 1,786.37 of it
        // booked to Food itself.
        let mut figures = known(&[531_381]);
        figures.add_part_of(eur(178_637), eur(531_381), 2);
        assert_eq!(
            flagged("You spent 1,786.37 EUR on Food.", &figures),
            ["1,786.37"]
        );
        assert_eq!(
            flagged(
                "Food: 5,313.81 EUR, of which 1.786,37 EUR on Food itself.",
                &figures
            ),
            Vec::<String>::new()
        );
        // The sign is checked as for any figure.
        assert_eq!(
            flagged("Food: 5313.81, and -1786.37 on Food itself.", &figures),
            ["1786.37"]
        );
        // A part that is also a figure of its own passes alone, e.g. when
        // a search listed the same amount.
        figures.extend(&known(&[178_637]));
        assert_eq!(
            flagged("You spent 1,786.37 EUR.", &figures),
            Vec::<String>::new()
        );
        // A parent with nothing booked to itself: its 0.00 alone is flagged.
        let mut home = known(&[80_000]);
        home.add_part_of(eur(0), eur(80_000), 2);
        assert!(!home.is_empty());
        assert_eq!(flagged("Home: 0.00 EUR.", &home), ["0.00"]);
        assert_eq!(
            flagged("Home: 800.00 EUR, 0.00 of it on Home itself.", &home),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_figure_passes_written_in_any_common_way() {
        let figures = known(&[-123_450, 5_320]);
        for answer in [
            "You spent 1234.50 EUR.",
            "You spent 1,234.50 €.",
            "Sie haben 1.234,50 € ausgegeben.",
            "Du hast 1 234,50 EUR ausgegeben.",
            "You spent €1,234.5 and then 53.2.",
            "Balance: -1234.5",
            "Kontostand: 53,20 EUR",
        ] {
            assert_eq!(flagged(answer, &figures), Vec::<String>::new(), "{answer}");
        }
    }

    #[test]
    fn an_invented_or_rounded_figure_is_flagged_where_it_stands() {
        let figures = known(&[-123_450]);
        let answer = "You spent 1,234.50 EUR, about 1,235 EUR, which is 12% more.";
        let found = check_numbers(answer, &figures);
        assert_eq!(
            found
                .iter()
                .map(|number| number.text.as_str())
                .collect::<Vec<_>>(),
            ["1,235", "12"]
        );
        assert_eq!(&answer[found[0].start..found[0].end], "1,235");
    }

    #[test]
    fn a_number_read_two_ways_passes_if_either_reading_is_known() {
        let mut thousands = Figures::new();
        thousands.add_count(1234);
        assert!(flagged("1.234 transactions", &thousands).is_empty());
        assert!(flagged("1,234 transactions", &thousands).is_empty());
        let mut small = Figures::new();
        small.add_money(
            Money::from_minor_units(1234, CurrencyCode::new("BHD").expect("a code")),
            3,
        );
        assert!(flagged("1.234 BHD", &small).is_empty());
        assert_eq!(flagged("1.235 BHD", &small), ["1.235"]);
    }

    #[test]
    fn dates_times_years_ordinals_and_names_are_not_figures() {
        let none = Figures::new();
        for answer in [
            "On 2026-10-25 and 25.10.2026 and 10/25/2026 at 14:30.",
            "On 25 October, 3rd of May, Oct 25th, 25. Oktober and 1.10.",
            "In 2026, for the 3rd time, see step M5 and account A000002.",
        ] {
            assert_eq!(flagged(answer, &none), Vec::<String>::new(), "{answer}");
        }
        // A year-like number next to a currency is money.
        assert_eq!(flagged("You paid 2000 EUR.", &none), ["2000"]);
        assert_eq!(flagged("You paid €2000.", &none), ["2000"]);
        assert_eq!(flagged("You paid 2000€.", &none), ["2000"]);
    }

    #[test]
    fn numbers_in_texts_from_functions_or_the_user_pass() {
        let mut figures = Figures::new();
        figures.add_text("Shop 24, build 0.261025.1");
        assert!(flagged("You paid Shop 24 (build 0.261025.1).", &figures).is_empty());
        assert_eq!(flagged("You paid Shop 25.", &figures), ["25"]);
    }

    #[test]
    fn a_sentence_end_or_a_list_is_no_decimal_mark() {
        let figures = known(&[5_320, 1_000]);
        assert!(flagged("It was 53.20. Then 10, then 53.2.", &figures).is_empty());
        assert_eq!(flagged("Odd: 1.2.3", &figures), ["1.2.3"]);
    }

    #[test]
    fn a_written_sign_must_match_the_books() {
        // M6-B133, D-574: the book has +500.00 and -120.00.
        let figures = known(&[50_000, -12_000]);
        for answer in [
            "You got -500 EUR.",
            "Kontostand: −500,00 EUR",
            "That is -€500.",
            "You were paid +120 EUR.",
            "Saldo: €-500",
        ] {
            assert_eq!(flagged(answer, &figures).len(), 1, "{answer}");
        }
        for answer in [
            "You got +500 EUR and spent -120 EUR.",
            "You got 500 EUR and spent 120 EUR.",
            "Rent – 120 EUR, salary 500 EUR.",
            "Between 120-500 EUR.",
            "Shop-120 got 500 EUR.",
        ] {
            assert_eq!(flagged(answer, &figures), Vec::<String>::new(), "{answer}");
        }
    }

    #[test]
    fn zero_counts_and_texts_pass_with_a_sign() {
        let mut figures = known(&[0]);
        figures.add_count(3);
        figures.add_text("Refund -15");
        assert!(flagged("A change of -0.00 EUR and +0 EUR.", &figures).is_empty());
        assert!(flagged("+3 transactions, a refund of -15 and +15.", &figures).is_empty());
        assert_eq!(flagged("-3 transactions", &figures), ["3"]);
        // A sign known in one result carries over to the next.
        let mut later = Figures::new();
        later.extend(&known(&[-700]));
        assert!(flagged("-7 EUR", &later).is_empty());
        assert_eq!(flagged("+7 EUR", &later), ["7"]);
    }

    #[test]
    fn huge_numbers_are_flagged_not_misread() {
        let figures = known(&[i64::MAX, i64::MIN]);
        let digits = "9".repeat(60);
        assert_eq!(flagged(&format!("{digits} EUR"), &figures), [digits]);
        assert!(flagged("92233720368547758.07 and 92233720368547758.08", &figures).is_empty());
    }

    /// `units` with two decimal places as people write it: `.` or `,` as
    /// the decimal mark, with or without groups of thousands.
    fn written(units: i64, style: u8) -> String {
        let magnitude = units.unsigned_abs();
        let (whole, cents) = (magnitude / 100, magnitude % 100);
        let digits = whole.to_string();
        let (group, mark) = match style {
            0 => (None, '.'),
            1 => (Some(','), '.'),
            2 => (Some('.'), ','),
            _ => (Some('\u{202F}'), ','),
        };
        let mut grouped = String::new();
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index) % 3 == 0 {
                grouped.extend(group);
            }
            grouped.push(digit);
        }
        let sign = if units < 0 { "-" } else { "" };
        format!("{sign}{grouped}{mark}{cents:02}")
    }

    proptest! {
        #[test]
        fn every_known_amount_passes_however_it_is_written(units: i64, style in 0..4u8) {
            let figures = known(&[units]);
            let answer = format!("The balance is {} EUR.", written(units, style));
            prop_assert_eq!(flagged(&answer, &figures), Vec::<String>::new());
        }

        #[test]
        fn the_opposite_sign_is_flagged(units in (1..i64::MAX), style in 0..4u8) {
            // D-574: -x for a book's +x, and +x for a book's -x.
            let positive = known(&[units]);
            let answer = format!("The balance is -{} EUR.", written(units, style));
            prop_assert_eq!(flagged(&answer, &positive).len(), 1);
            let negative = known(&[-units]);
            let answer = format!("The balance is +{} EUR.", written(units, style));
            prop_assert_eq!(flagged(&answer, &negative).len(), 1);
        }
    }
}
