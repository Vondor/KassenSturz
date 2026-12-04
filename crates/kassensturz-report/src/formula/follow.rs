// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Saved formulas follow the categories and groups they name (D-1021).
//!
//! A formula keeps its names as text (D-292), so renaming or moving a
//! category, or adding one of the same name, could leave a saved chart
//! naming nothing or something else. [`keeping_formulas`] runs such a change
//! as one user action and, in the same action, rewrites every name of every
//! saved chart and dashboard that named one category or group before the
//! change and no longer names exactly that one after it. Undo takes back the
//! change and the rewritten formulas together. Nothing else in a formula
//! changes: its periods, numbers, functions and spacing stay as written, and
//! the book's format stays the same (formulas are still text).

use std::collections::HashSet;

use kassensturz_core::{Date, GroupMember, ViewId};
use kassensturz_store::{Action, Book, StoreError};

use super::eval::{fits, the_one};
use super::lex::{self, Form, Kind as Token};
use super::names::ways_to_write;
use crate::schema::{Kind, Setting};
use crate::source::Kind as Side;
use crate::{Document, Item, Period, ReportError, Source};

/// One name of a stored formula and what it named.
struct Anchored {
    /// Bytes of the name in the formula, with its kind in front if written.
    start: usize,
    end: usize,
    /// The name as written, without quotes, and the kind written in front
    /// (`Income.`), kept when it is rewritten.
    text: String,
    side: Option<Side>,
    named: GroupMember,
}

/// A formula of a document: where it sits, its text, its anchored names.
struct Slot {
    /// The entry of the document, the property and, for a column, which.
    entry: usize,
    key: &'static str,
    column: Option<usize>,
    text: String,
    names: Vec<Anchored>,
}

/// The formulas of one saved document that name something.
struct Saved {
    id: ViewId,
    document: Document,
    slots: Vec<Slot>,
}

/// The categories and groups of the book, without any money: the names are
/// all that is looked up.
fn names_of(book: &Book) -> Result<Source, ReportError> {
    let day = Date::constant(2000, 1, 1);
    let period = Period::new(day, day)?;
    Source::read(book, period)
}

/// What `text`'s name stands for in `source`, as a formula would read it.
fn named(source: &Source, text: &str, side: Option<Side>) -> Option<GroupMember> {
    the_one(&fits(source, text, side), text)
}

/// The names of `text` with what each names in `source`. Names that name
/// nothing or more than one today, the terms (`Spending.ALL`, `Plans.…`)
/// and, in a column's formula, the names of the chart's other columns are
/// left out: they are not this change's to keep.
fn anchored(source: &Source, text: &str, columns: &HashSet<String>) -> Vec<Anchored> {
    let (Ok(tokens), Ok(formula)) = (
        lex::tokens(text, Form::CANONICAL),
        crate::Formula::parse(text),
    ) else {
        // A formula with a mistake shows it on its chart anyway.
        return Vec::new();
    };
    let mut found = Vec::new();
    for name in &formula.tree.names {
        if name.all || name.plan.is_some() {
            continue;
        }
        if name.side.is_none() && columns.contains(&name.text.trim().to_lowercase()) {
            continue;
        }
        let Some(first) = tokens.iter().position(|token| token.at == name.at) else {
            continue;
        };
        // `Income . name` is three tokens; a name alone is one.
        let last = if name.side.is_some() {
            first + 2
        } else {
            first
        };
        let Some(end) = tokens.get(last).map(|token| token.end) else {
            continue;
        };
        if !matches!(tokens[last].kind, Token::Name(_) | Token::Quoted(_)) {
            continue;
        }
        if let Some(member) = named(source, &name.text, name.side) {
            found.push(Anchored {
                start: tokens[first].start,
                end,
                text: name.text.clone(),
                side: name.side,
                named: member,
            });
        }
    }
    found
}

/// Every saved chart's and dashboard's formulas that name something.
fn saved(book: &Book, source: &Source) -> Result<Vec<Saved>, StoreError> {
    let mut all = Vec::new();
    for view in book.views(None)? {
        let Ok(document) = Document::read(&view.document) else {
            continue;
        };
        let mut slots = Vec::new();
        for (index, entry) in document.entries.iter().enumerate() {
            let Item::Component(component) = &entry.item else {
                continue;
            };
            for (property, setting) in component.settings() {
                match (property.kind, setting) {
                    (Kind::Formula, Setting::Text(text)) if !text.is_empty() => {
                        slots.push(Slot {
                            entry: index,
                            key: property.key,
                            column: None,
                            text: text.clone(),
                            names: anchored(source, text, &HashSet::new()),
                        });
                    }
                    (Kind::Columns, Setting::Columns(list)) => {
                        // A column's formula may name the columns that have
                        // members (D-341); those are not categories.
                        let columns: HashSet<String> = list
                            .iter()
                            .filter(|column| column.formula.is_empty())
                            .map(|column| column.name.trim().to_lowercase())
                            .collect();
                        for (at, column) in list.iter().enumerate() {
                            if column.formula.is_empty() {
                                continue;
                            }
                            slots.push(Slot {
                                entry: index,
                                key: property.key,
                                column: Some(at),
                                text: column.formula.clone(),
                                names: anchored(source, &column.formula, &columns),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        slots.retain(|slot| !slot.names.is_empty());
        if !slots.is_empty() {
            all.push(Saved {
                id: view.id,
                document,
                slots,
            });
        }
    }
    Ok(all)
}

/// How `member` is written now, with `side` in front if the formula wrote
/// one; `None` when no way of writing names exactly it.
fn written_now(source: &Source, member: GroupMember, side: Option<Side>) -> Option<String> {
    ways_to_write(source, member)?
        .into_iter()
        .filter(|(_, with_side, _)| side.is_none_or(|side| *with_side == Some(side)))
        .find(|(_, with_side, lookup)| named(source, lookup, *with_side) == Some(member))
        .map(|(text, _, _)| text)
}

/// `slot`'s text with every name that no longer names what it named written
/// anew; `None` when nothing has to change.
fn rewritten(source: &Source, slot: &Slot) -> Option<String> {
    let mut text = slot.text.clone();
    let mut changed = false;
    // From the end, so the earlier names' bytes stay where they are.
    for name in slot.names.iter().rev() {
        if named(source, &name.text, name.side) == Some(name.named) {
            continue;
        }
        if let Some(new) = written_now(source, name.named, name.side) {
            text.replace_range(name.start..name.end, &new);
            changed = true;
        }
    }
    changed.then_some(text)
}

/// Runs `change` as one user action ([`Book::as_one_action`]) and keeps
/// every saved formula naming what it named before (D-1021): a name that no
/// longer names exactly the same category or group is written anew, in the
/// same action, so undo takes both back. A name that can't be written so
/// that it names exactly that one stays as it was, and its chart says what
/// is wrong, as before.
///
/// Use it for every change to the names or the tree of the categories and
/// groups: renaming, moving, adding one, and changing a group.
///
/// # Errors
///
/// What `change` returns, or the book's error when a saved chart can't be
/// read or written; then nothing is changed.
pub fn keeping_formulas<T, E>(
    book: &mut Book,
    action: Action,
    change: impl FnOnce(&mut Book) -> Result<T, E>,
) -> Result<T, E>
where
    E: From<StoreError>,
{
    let saved = match store_error(names_of(book))? {
        Some(before) => saved(book, &before)?,
        None => Vec::new(),
    };
    book.as_one_action(action, |book| {
        let value = change(book)?;
        if saved.is_empty() {
            return Ok(value);
        }
        let Some(after) = store_error(names_of(book))? else {
            return Ok(value);
        };
        for mut one in saved {
            // A document the change itself edited or removed is left as the
            // change left it: what it wrote wins (an AI change set may write
            // a chart and rename a category together).
            let now = match book.view(one.id) {
                Ok(view) => Document::read(&view.document).ok(),
                Err(StoreError::UnknownView(_)) => None,
                Err(error) => return Err(error.into()),
            };
            if now.as_ref() != Some(&one.document) {
                continue;
            }
            let mut changed = false;
            for slot in &one.slots {
                let Some(text) = rewritten(&after, slot) else {
                    continue;
                };
                let Some(Item::Component(component)) = one
                    .document
                    .entries
                    .get_mut(slot.entry)
                    .map(|entry| &mut entry.item)
                else {
                    continue;
                };
                let setting = match (slot.column, component.get(slot.key)) {
                    (None, _) => Setting::Text(text),
                    (Some(at), Some(Setting::Columns(list))) => {
                        let mut list = list.clone();
                        if let Some(column) = list.get_mut(at) {
                            column.formula = text;
                        }
                        Setting::Columns(list)
                    }
                    _ => continue,
                };
                if component.set(slot.key, setting).is_ok() {
                    changed = true;
                }
            }
            if changed {
                book.edit_view(one.id, &one.document.to_json())?;
            }
        }
        Ok(value)
    })
}

/// The book's error while only names are read; any other leaves the
/// formulas as they are, since nothing was looked up.
fn store_error(result: Result<Source, ReportError>) -> Result<Option<Source>, StoreError> {
    match result {
        Ok(source) => Ok(Some(source)),
        Err(ReportError::Store(error)) => Err(error),
        Err(_) => Ok(None),
    }
}
