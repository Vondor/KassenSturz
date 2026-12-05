// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The charts as a QML object (M6a.3, D-276), on the book the app has open
//! (`session.rs`). The work is in `charts.rs`; this file turns a chart model
//! into the plain values QML reads.
//!
//! QML gets labels, names and amounts as text. Each point also has a
//! `value`, a drawing value that only places the mark (AGENTS.md §5), and a
//! `minorUnits` text with the exact amount.

use core::pin::Pin;

use cxx_qt::CxxQtType;
use cxx_qt_lib::{QString, QVariant};
use kassensturz_charts::{
    ChangeMark, ChartModel, ComparedTable, DailyLook, FlowModel, HiddenNote, Prepared, Series,
    Slices, WHOLE,
};
use kassensturz_core::ErrorParam;

use crate::charts::{self, ChartSet, ChartsError, Request};
use crate::number_format::app_locale;
use crate::properties;
use crate::scope::Scope;
use crate::session;
use crate::variant::{list, map, text};
use kassensturz_report::MONEY_FLOW;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;

        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    extern "RustQt" {
        /// One chart of the open book's data per currency. Ask for one with
        /// `show`; `view` then holds an object with `charts` (a list of
        /// charts, empty when there was nothing to show) or an `error`.
        #[qobject]
        #[qml_element]
        #[qproperty(QVariant, view, READ, NOTIFY)]
        type BookCharts = super::BookChartsRust;
    }

    extern "RustQt" {
        /// Shows `dataset` (`spending_by_category` or
        /// `income_expense_by_month`) as a chart of `kind` (`line`, `bar`,
        /// `stacked-bar`, `area`, `pie` or `donut`) for `period`
        /// (`this-month`, `last-month`, `last-12-months`, `this-year`,
        /// `last-year` or a month as `YYYY-MM`). `grouping` is `top-level` or `each` and matters for
        /// spending only.
        #[qinvokable]
        fn show(
            self: Pin<&mut BookCharts>,
            dataset: &QString,
            kind: &QString,
            period: &QString,
            grouping: &QString,
        );

        /// As `show`, for a component of a dashboard (M6b.5): `chosen` is the
        /// IDs of My groups (spending) or of the categories and groups of a
        /// chart over time, separated by commas (`params.groups`,
        /// `params.series`), and `show_hidden` shows the hidden categories
        /// anyway (`props.show_hidden`). After the list in `chosen` and a `;`
        /// come the categories and groups spending is limited to, separated
        /// by commas (`params.categories`, D-331); none for all.
        #[qinvokable]
        #[cxx_name = "showWith"]
        fn show_with(
            self: Pin<&mut BookCharts>,
            dataset: &QString,
            kind: &QString,
            period: &QString,
            grouping: &QString,
            chosen: &QString,
            show_hidden: bool,
        );

        /// Shows a custom chart (M6e.3): `spec` is the description exactly as
        /// the user wrote it, `partial` whether to leave out the parts that
        /// are not supported here (D-508), `period` as for `show`. `chosen`
        /// holds the choices of the dataset the description names (Q-353):
        /// the IDs of the series of a chart over time, then `;` and the IDs
        /// of the categories whose budgets are shown, each list separated by
        /// commas. The description is read again on every call, so the
        /// result is never older than the text.
        #[qinvokable]
        #[cxx_name = "showCustom"]
        fn show_custom(
            self: Pin<&mut BookCharts>,
            spec: &QString,
            partial: bool,
            period: &QString,
            chosen: &QString,
        );

        /// Gives the words the screen writes for the answers "yes" and "no"
        /// in the user's language (D-525). A custom chart marks those
        /// answers in the names it holds; the next `showCustom` writes the
        /// words in their place. Empty text means the English words.
        #[qinvokable]
        #[cxx_name = "setAnswerWords"]
        fn set_answer_words(self: Pin<&mut BookCharts>, yes: &QString, no: &QString);

        /// Sets the filters the next requests are narrowed by (M6c.7, D-350):
        /// the `scope` text the dashboard's layout gives a component (empty
        /// for none). Call it before `show` or `showWith`; it does not ask
        /// again by itself.
        #[qinvokable]
        #[cxx_name = "setScope"]
        fn set_scope(self: Pin<&mut BookCharts>, scope: &QString);

        /// Reads the open book again for the last request, e.g. after a
        /// screen changed the book or the number format changed.
        #[qinvokable]
        fn refresh(self: Pin<&mut BookCharts>);
    }
}

/// The Rust side of [`qobject::BookCharts`].
#[derive(Default)]
pub struct BookChartsRust {
    view: QVariant,
    request: Option<Request>,
    scope: Scope,
    answer_words: (String, String),
}

impl qobject::BookCharts {
    fn show(
        mut self: Pin<&mut Self>,
        dataset: &QString,
        kind: &QString,
        period: &QString,
        grouping: &QString,
    ) {
        let scope = self.rust().scope.clone();
        self.as_mut().rust_mut().request = Some(Request {
            dataset: dataset.to_string(),
            kind: kind.to_string(),
            period: period.to_string(),
            grouping: grouping.to_string(),
            scope,
            ..Request::default()
        });
        self.refresh();
    }

    fn show_with(
        mut self: Pin<&mut Self>,
        dataset: &QString,
        kind: &QString,
        period: &QString,
        grouping: &QString,
        chosen: &QString,
        show_hidden: bool,
    ) {
        // Each dataset reads only the list it uses. The text holds the list of
        // groups or series, then `;` and the list of categories the chart is
        // limited to (D-331).
        // After a second `;` come the columns of the chart as a JSON list of
        // `{"name", "members"}` (D-339); it may hold `;` itself.
        let chosen = chosen.to_string();
        let mut parts = chosen.splitn(3, ';');
        let (chosen, only, columns) = (
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
        );
        let columns: Vec<(String, Vec<String>, String)> =
            properties::read_columns(columns, &|formula| Some(formula.to_owned()))
                .unwrap_or_default()
                .into_iter()
                .map(|column| (column.name, column.members, column.formula))
                .collect();
        let id_list = |text: &str| -> Vec<String> {
            text.split(',')
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let ids = id_list(chosen);
        let scope = self.rust().scope.clone();
        self.as_mut().rust_mut().request = Some(Request {
            dataset: dataset.to_string(),
            kind: kind.to_string(),
            period: period.to_string(),
            grouping: grouping.to_string(),
            groups: ids.clone(),
            categories: id_list(only),
            series: ids,
            show_hidden,
            columns,
            scope,
            custom: None,
        });
        self.refresh();
    }

    fn set_answer_words(mut self: Pin<&mut Self>, yes: &QString, no: &QString) {
        self.as_mut().rust_mut().answer_words = (yes.to_string(), no.to_string());
    }

    fn show_custom(
        mut self: Pin<&mut Self>,
        spec: &QString,
        partial: bool,
        period: &QString,
        chosen: &QString,
    ) {
        let chosen = chosen.to_string();
        let (series, categories) = chosen.split_once(';').unwrap_or((&chosen, ""));
        let id_list = |text: &str| -> Vec<String> {
            text.split(',')
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let scope = self.rust().scope.clone();
        let words = self.rust().answer_words.clone();
        self.as_mut().rust_mut().request = Some(Request {
            period: period.to_string(),
            series: id_list(series),
            categories: id_list(categories),
            scope,
            custom: Some(charts::Custom {
                spec: spec.to_string(),
                partial,
                yes: words.0,
                no: words.1,
            }),
            ..Request::default()
        });
        self.refresh();
    }

    fn set_scope(mut self: Pin<&mut Self>, scope: &QString) {
        self.as_mut().rust_mut().scope = Scope::from_text(&scope.to_string());
    }

    fn refresh(mut self: Pin<&mut Self>) {
        let Some(request) = self.rust().request.clone() else {
            return;
        };
        let locale = app_locale();
        let view = match session::with_book(|book| charts::charts(book, &locale, &request)) {
            Some(result) => view_object(&result),
            None => QVariant::default(),
        };
        self.as_mut().rust_mut().view = view;
        self.as_mut().view_changed();
    }
}

/// The marker (a second mark besides the color) of palette index `color`:
/// the first four series get one, the others none, as -1 (D-283).
fn marker(color: u16) -> i32 {
    if color < 4 { i32::from(color) } else { -1 }
}

fn count(value: usize) -> QVariant {
    QVariant::from(&i32::try_from(value).unwrap_or(i32::MAX))
}

/// The key QML tells series apart by: the series' fixed name, or for a series
/// the user chose its place, since those share the key `series`.
fn series_key(series: &Series, index: usize) -> String {
    match series.name {
        Some(_) => format!("series-{index}"),
        None => series.key.to_owned(),
    }
}

/// The hidden categories a chart leaves out as QML reads them: `first`, the
/// number of `more` and the `total`, or an empty object when nothing is
/// hidden (the screen writes the sentence, D-034).
fn hidden_object(note: Option<&HiddenNote>) -> QVariant {
    match note {
        Some(note) => map([
            ("first", text(&note.first)),
            ("more", count(note.more)),
            ("total", text(&note.total)),
        ]),
        None => map([]),
    }
}

/// What a round chart says about its slices, as QML reads it: the place of
/// "Other" (-1 for none), what it holds, and for every slice its share as
/// text and whether it carries its name or can't be drawn. Empty lists for
/// the other kinds of chart.
fn slices_object(slices: &Slices) -> QVariant {
    let other = slices
        .other
        .map_or(-1, |index| i32::try_from(index).unwrap_or(-1));
    let flags = |flags: &[bool]| list(flags.iter().map(QVariant::from));
    map([
        ("other", QVariant::from(&other)),
        (
            "holds",
            list(
                slices
                    .holds
                    .iter()
                    .map(|(name, label)| map([("name", text(name)), ("label", text(label))])),
            ),
        ),
        (
            "shares",
            list(slices.shares.iter().map(|share| text(share))),
        ),
        ("named", flags(&slices.named)),
        ("undrawn", flags(&slices.undrawn)),
    ])
}

/// An amount's drawing value, which only places a mark.
fn drawing(value: f64) -> QVariant {
    QVariant::from(&value)
}

/// The `params.average` word a spending chart's amount column names
/// (D-648); empty for a chart of totals.
fn per_word(model: &ChartModel) -> &'static str {
    match model.table.columns.get(1).copied() {
        Some("per_month") => "per-month",
        Some("per_quarter") => "per-quarter",
        Some("per_year") => "per-year",
        _ => "",
    }
}

fn chart_object(model: &ChartModel, prepared: &Prepared) -> QVariant {
    let round = model.kind.is_round();
    let series =
        model
            .series
            .iter()
            .zip(&prepared.series)
            .enumerate()
            .map(|(index, (series, drawn))| {
                let points = series.points.iter().zip(&drawn.values).enumerate().map(
                    |(index, (point, &value))| {
                        // A slice takes the palette color of its place, a bar or line
                        // the color of its series.
                        let color = if round {
                            model.slice_color(index)
                        } else {
                            series.color
                        };
                        map([
                            ("label", text(&point.label)),
                            ("minorUnits", text(&point.minor_units.to_string())),
                            ("value", drawing(value)),
                            ("color", QVariant::from(&i32::from(color))),
                            ("marker", QVariant::from(&marker(color))),
                        ])
                    },
                );
                map([
                    ("key", text(&series_key(series, index))),
                    ("name", text(series.name.as_deref().unwrap_or(""))),
                    ("color", QVariant::from(&i32::from(series.color))),
                    ("marker", QVariant::from(&marker(series.color))),
                    ("points", list(points)),
                ])
            });
    let ticks = model
        .ticks
        .iter()
        .zip(&prepared.ticks)
        .map(|(tick, &value)| {
            map([
                ("label", text(&tick.label)),
                ("minorUnits", text(&tick.minor_units.to_string())),
                ("value", drawing(value)),
            ])
        });
    let table = map([
        ("currency", text(&model.table.currency)),
        (
            "columns",
            list(model.table.columns.iter().map(|name| text(name))),
        ),
        (
            "rows",
            list(
                model
                    .table
                    .rows
                    .iter()
                    .map(|row| list(row.iter().map(|cell| text(cell)))),
            ),
        ),
    ]);
    let unsorted = model
        .unsorted
        .map_or(-1, |index| i32::try_from(index).unwrap_or(-1));
    let overlays = overlays_object(model, prepared);
    let compared = compared_object(model.compared.as_ref());
    map([
        ("kind", text(model.kind.key())),
        ("dataset", text(model.dataset)),
        ("currency", text(&model.currency)),
        ("round", QVariant::from(&round)),
        ("total", text(&model.total)),
        // What a spending chart's amounts are an average per (D-648), as a
        // `params.average` word; empty for totals.
        ("per", text(per_word(model))),
        ("hidden", hidden_object(model.hidden.as_ref())),
        ("slices", slices_object(&model.slices)),
        // The free colors of a custom chart, as `#RRGGBB` text: a color
        // index from `ChartPalette.extraColorBase` on is one of these
        // (M7a.10, D-588).
        (
            "extraColors",
            list(model.extra_colors.iter().map(|color| text(&color.to_hex()))),
        ),
        ("count", count(model.categories.len())),
        ("unsortedIndex", QVariant::from(&unsorted)),
        (
            "categories",
            list(model.categories.iter().map(|name| text(name))),
        ),
        ("series", list(series)),
        ("overlays", overlays),
        ("ticks", list(ticks)),
        ("table", table),
        ("compared", compared),
        ("daily", daily_object(model.daily.as_ref())),
    ])
}

/// How a panel of a daily balance is drawn (US7, #1036, D-794): its
/// `panel` (`balance` or `macd`), how each series is drawn (`draws`, in the
/// order of `series`), the places along the axis with a name (`axis`, each
/// `index` and `name`) and whether the first day is the accounts' first
/// entry (`startsLate`). Empty for every other chart: `panel` is empty.
fn daily_object(daily: Option<&DailyLook>) -> QVariant {
    let index = |value: usize| QVariant::from(&i32::try_from(value).unwrap_or(0));
    match daily {
        Some(daily) => map([
            ("panel", text(daily.panel)),
            ("draws", list(daily.draws.iter().map(|draw| text(draw)))),
            (
                "axis",
                list(
                    daily
                        .axis
                        .iter()
                        .map(|(at, name)| map([("index", index(*at)), ("name", text(name))])),
                ),
            ),
            ("startsLate", QVariant::from(&daily.starts_late)),
        ]),
        None => map([
            ("panel", text("")),
            ("draws", list(core::iter::empty())),
            ("axis", list(core::iter::empty())),
            ("startsLate", QVariant::from(&false)),
        ]),
    }
}

/// The money-flow chart as QML reads it (US7, #821, D-758): its nodes and
/// bands with the places in whole millionths of the chart's height (`whole`
/// is one chart height; they only place marks) and every amount as text.
fn flow_object(model: &FlowModel) -> QVariant {
    let index = |value: usize| QVariant::from(&i32::try_from(value).unwrap_or(0));
    let place = |value: i64| QVariant::from(&i32::try_from(value).unwrap_or(0));
    let nodes =
        model.nodes.iter().map(|node| {
            map([
                ("kind", text(node.kind.key())),
                ("name", text(&node.name)),
                ("column", index(node.column)),
                ("y", place(node.y)),
                ("height", place(node.height)),
                ("label", text(&node.label)),
                ("account", text(node.account.as_deref().unwrap_or(""))),
                ("category", text(node.category.as_deref().unwrap_or(""))),
                (
                    "holds",
                    list(node.holds.iter().map(|(name, amount)| {
                        map([("name", text(name)), ("label", text(amount))])
                    })),
                ),
            ])
        });
    let bands = model.bands.iter().map(|band| {
        map([
            ("from", index(band.from)),
            ("to", index(band.to)),
            ("yFrom", place(band.y_from)),
            ("yTo", place(band.y_to)),
            ("thickness", place(band.thickness)),
            ("label", text(&band.label)),
            ("assumed", text(&band.assumed)),
            ("returned", text(&band.returned)),
        ])
    });
    map([
        ("kind", text("flow")),
        ("dataset", text(MONEY_FLOW)),
        ("currency", text(&model.currency)),
        ("total", text(&model.total)),
        ("whole", place(WHOLE)),
        ("columns", index(model.columns)),
        ("nodes", list(nodes)),
        ("bands", list(bands)),
        ("elsewhere", list(model.elsewhere.iter().map(|t| text(t)))),
    ])
}

/// How the rows of a comparison table changed (US6, #789, D-760): for each
/// row and for the total its `direction` (`up`, `down`, `same`), `tone`
/// (`good`, `bad`, `same`) and `reach` (how many steps of
/// `CHANGE_STEPS` the change in percent reaches), and the total row's
/// cells. Empty lists and an empty mark for a chart that doesn't compare.
fn compared_object(compared: Option<&ComparedTable>) -> QVariant {
    let mark = |mark: &ChangeMark| {
        map([
            ("direction", text(mark.direction)),
            ("tone", text(mark.tone)),
            ("reach", count(mark.reach)),
        ])
    };
    match compared {
        Some(compared) => map([
            ("marks", list(compared.marks.iter().map(mark))),
            ("total", list(compared.total.iter().map(|cell| text(cell)))),
            ("totalMark", mark(&compared.total_mark)),
        ]),
        None => map([
            ("marks", list(core::iter::empty())),
            ("total", list(core::iter::empty())),
            ("totalMark", map([])),
        ]),
    }
}

/// The layers a custom chart puts over its own marks, as QML reads them
/// (M6e.2): for each its mark word and series, and for each series its name,
/// color and items. An item has its `category` (-1 for a mark that runs across
/// the chart), whether it has a value (`hasValue`, false for a mark that runs
/// from bottom to top), the drawing `value`, its `label`, its `text` and its
/// dot `size`. A built-in chart has none.
fn overlays_object(model: &ChartModel, prepared: &Prepared) -> QVariant {
    list(
        model
            .overlays
            .iter()
            .zip(&prepared.overlays)
            .map(|(overlay, drawn)| {
                let series = overlay.series.iter().zip(drawn).map(|(series, values)| {
                    let items = series.items.iter().zip(values).map(|(item, value)| {
                        let category = item
                            .category
                            .map_or(-1, |at| i32::try_from(at).unwrap_or(-1));
                        map([
                            ("category", QVariant::from(&category)),
                            ("hasValue", QVariant::from(&value.is_some())),
                            ("value", drawing(value.unwrap_or(0.0))),
                            ("label", text(&item.label)),
                            ("text", text(&item.text)),
                            ("size", QVariant::from(&i32::from(item.size))),
                        ])
                    });
                    map([
                        ("name", text(&series.name)),
                        ("color", QVariant::from(&i32::from(series.color))),
                        ("marker", QVariant::from(&marker(series.color))),
                        ("items", list(items)),
                    ])
                });
                map([("mark", text(overlay.mark.key())), ("series", list(series))])
            }),
    )
}

/// How one parameter of an error is shown to QML as text.
fn param_text(name: &str, value: &ErrorParam, code: &str) -> String {
    match value {
        ErrorParam::Keyword(word) => (*word).to_owned(),
        // How many parts of a description are not supported (M6e.3).
        ErrorParam::Number(number) => number.to_string(),
        // The currencies of a mixed-currency formula banner (B-493).
        ErrorParam::Currency(currency) => currency.to_string(),
        // Where in a description something is wrong: the user's own
        // words, shown as plain text and never as a message (D-034).
        ErrorParam::Text(path) if name == "path" => path.clone(),
        // The name a formula mistake is about is the user's own word,
        // shown as text in a message with a place for it (B-479).
        ErrorParam::Text(word) if code.starts_with("report.formula-") => word.clone(),
        _ => String::new(),
    }
}

/// The error of a request as QML gets it: its code, and for an unsupported
/// kind the kind. A request with a name that isn't one of the fixed ones is a
/// mistake in the screen and logged, not shown.
pub(crate) fn error_object(error: &ChartsError) -> QVariant {
    let Some(report) = error.report() else {
        if let ChartsError::UnknownName(what) = error {
            eprintln!("kassensturz: a chart was asked for with an unknown {what}");
        }
        return map([("error", map([("code", text("charts.bad-request"))]))]);
    };
    let params = report.params.iter().map(|(name, value)| {
        let shown = param_text(name, value, report.code);
        (*name, text(&shown))
    });
    let mut entries = vec![("code", text(report.code))];
    entries.extend(params);
    let cause = report.cause.as_ref().map(|cause| text(cause.code));
    if let Some(cause) = cause {
        entries.push(("cause", cause));
    }
    map([("error", map(entries))])
}

fn view_object(result: &Result<ChartSet, ChartsError>) -> QVariant {
    match result {
        Ok(set) => map([
            (
                "empty",
                QVariant::from(&(set.charts.is_empty() && set.flows.is_empty())),
            ),
            ("missing", count(set.missing)),
            (
                "shared",
                list(set.shared.iter().map(|shared| {
                    map([
                        ("category", text(&shared.path.join(" › "))),
                        (
                            "columns",
                            list(shared.columns.iter().map(|name| text(name))),
                        ),
                    ])
                })),
            ),
            (
                "totals",
                list(set.totals.iter().map(|(column, amounts)| {
                    map([
                        ("column", text(column)),
                        ("amounts", list(amounts.iter().map(|amount| text(amount)))),
                    ])
                })),
            ),
            (
                "charts",
                list(
                    set.charts
                        .iter()
                        .map(|(model, prepared)| chart_object(model, prepared))
                        .chain(set.flows.iter().map(flow_object)),
                ),
            ),
            ("filter", set.filter.object()),
            // What a custom chart's description calls itself (M6e.3): the
            // user's own text, empty for a built-in chart.
            ("title", text(&set.title)),
            ("description", text(&set.description)),
        ]),
        Err(error) => error_object(error),
    }
}

#[cfg(test)]
mod tests {
    use kassensturz_core::{
        Account, AccountId, AccountKind, AccountType, CurrencyCode, Money, Split, Transaction,
        TransactionId,
    };
    use kassensturz_store::Book;

    use super::*;
    use crate::register::tests::TestLocale;
    use crate::variant::read_back::{
        elements, flag_of, keys, list_of, number_of, object_of, text_of,
    };

    const EUR: CurrencyCode = match CurrencyCode::new("EUR") {
        Ok(code) => code,
        Err(_) => panic!("EUR is a valid code"),
    };

    fn account(book: &mut Book, name: &str, kind: AccountKind) -> AccountId {
        let id = AccountId::generate();
        book.add_account(&Account {
            id,
            name: name.into(),
            kind,
            currency: EUR,
            account_type: (kind == AccountKind::Asset).then_some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        })
        .expect("account added");
        id
    }

    /// Salary, rent, groceries and money not sorted yet, in the months
    /// before `TestLocale`'s today.
    fn book() -> Book {
        let mut book = Book::create_in_memory().expect("book created");
        book.use_currency(EUR).expect("currency used");
        let checking = account(&mut book, "Checking account", AccountKind::Asset);
        let rent = account(&mut book, "Rent", AccountKind::Expense);
        let groceries = account(&mut book, "Groceries", AccountKind::Expense);
        let salary = account(&mut book, "Salary", AccountKind::Income);
        let add = |book: &mut Book, month: i8, parts: &[(Option<AccountId>, i64)]| {
            let splits = parts
                .iter()
                .map(|&(account, amount)| match account {
                    Some(account) => Split::new(account, Money::from_minor_units(amount, EUR)),
                    None => Split::uncategorized(Money::from_minor_units(amount, EUR)),
                })
                .collect();
            let day = kassensturz_core::Date::new(2026, month, 3).expect("a date");
            let transaction =
                Transaction::new(TransactionId::generate(), day, None, splits).expect("balanced");
            book.add_transaction(&transaction).expect("added");
        };
        for month in [8, 9] {
            add(
                &mut book,
                month,
                &[(Some(checking), 250_000), (Some(salary), -250_000)],
            );
            add(
                &mut book,
                month,
                &[(Some(checking), -80_000), (Some(rent), 80_000)],
            );
        }
        add(
            &mut book,
            9,
            &[(Some(checking), -5_320), (Some(groceries), 5_320)],
        );
        add(&mut book, 9, &[(Some(checking), -1_234), (None, 1_234)]);
        book
    }

    fn request(dataset: &str, kind: &str) -> Request {
        Request {
            dataset: dataset.into(),
            kind: kind.into(),
            period: "last-12-months".into(),
            grouping: "each".into(),
            ..Request::default()
        }
    }

    fn view_of(request: &Request) -> QVariant {
        let result = charts::charts(&book(), &TestLocale, request);
        view_object(&result)
    }

    #[test]
    fn a_daily_balance_reads_back_as_two_panels_the_way_qml_reads_them() {
        // US7, #1036, D-794: the balance panel and the MACD panel, each with
        // how its series are drawn, the axis names and every figure of a day.
        let view = view_of(&Request {
            grouping: "balance-averages-macd".into(),
            ..request("daily_balance", "line")
        });
        let shown = list_of(&view, "charts");
        assert_eq!(shown.len(), 2);
        let panels: Vec<QVariant> = shown
            .iter()
            .map(|chart| object_of(chart, "daily"))
            .collect();
        for daily in &panels {
            assert_eq!(keys(daily), ["axis", "draws", "panel", "startsLate"]);
            // The book's first entry is on 3 August, inside the last 12
            // months: the chart starts there and says so.
            assert!(flag_of(daily, "startsLate"));
        }
        assert_eq!(text_of(&panels[0], "panel"), "balance");
        assert_eq!(text_of(&panels[1], "panel"), "macd");
        let draws = |daily: &QVariant| -> Vec<String> {
            list_of(daily, "draws")
                .iter()
                .map(|draw| draw.value::<QString>().expect("text").to_string())
                .collect()
        };
        assert_eq!(
            draws(&panels[0]),
            ["step", "line", "dashed", "none", "none", "none"]
        );
        assert_eq!(
            draws(&panels[1]),
            ["bars", "line", "dashed", "none", "none", "none"]
        );
        let axis = list_of(&panels[0], "axis");
        assert_eq!(keys(&axis[0]), ["index", "name"]);
        // 1 September and 1 October.
        assert_eq!(axis.len(), 2);
        let chart = &shown[0];
        assert_eq!(text_of(chart, "dataset"), "daily_balance");
        // 3 August to today, 19 October.
        assert_eq!(number_of(chart, "count"), 78);
        let series = list_of(chart, "series");
        let keys_of: Vec<String> = series.iter().map(|s| text_of(s, "key")).collect();
        assert_eq!(
            keys_of,
            [
                "balance",
                "daily_average_12",
                "daily_average_26",
                "daily_macd",
                "daily_signal",
                "daily_gap"
            ]
        );
        // The last day's balance is everything booked by today.
        let points = list_of(&series[0], "points");
        assert_eq!(
            text_of(points.last().expect("a day"), "minorUnits"),
            "333446"
        );
        // A chart that is not a daily balance has an empty look.
        let other = list_of(&view_of(&request("spending_by_category", "pie")), "charts");
        assert_eq!(text_of(&object_of(&other[0], "daily"), "panel"), "");
    }

    #[test]
    fn a_spending_chart_reads_back_the_way_qml_reads_it() {
        let view = view_of(&request("spending_by_category", "pie"));
        assert_eq!(
            keys(&view),
            [
                "charts",
                "description",
                "empty",
                "filter",
                "missing",
                "shared",
                "title",
                "totals"
            ]
        );
        assert_eq!(number_of(&view, "missing"), 0);
        assert!(!flag_of(&view, "empty"));
        // A built-in chart has no description of its own.
        assert_eq!(text_of(&view, "title"), "");
        let shown = list_of(&view, "charts");
        assert_eq!(shown.len(), 1);
        let chart = &shown[0];
        assert_eq!(
            keys(chart),
            [
                "categories",
                "compared",
                "count",
                "currency",
                "daily",
                "dataset",
                "extraColors",
                "hidden",
                "kind",
                "overlays",
                "per",
                "round",
                "series",
                "slices",
                "table",
                "ticks",
                "total",
                "unsortedIndex"
            ]
        );
        assert_eq!(text_of(chart, "kind"), "pie");
        assert_eq!(text_of(chart, "dataset"), "spending_by_category");
        assert_eq!(text_of(chart, "currency"), "EUR");
        assert!(flag_of(chart, "round"));
        assert_eq!(number_of(chart, "count"), 3);
        assert_eq!(text_of(chart, "total"), "1.665,54 €".replace('.', ""));
        let names: Vec<String> = list_of(chart, "categories")
            .iter()
            .map(|name| name.value::<QString>().expect("text").to_string())
            .collect();
        // Money not sorted yet has no text here: the screen writes it.
        assert_eq!(names, ["Rent", "Groceries", ""]);
        assert_eq!(number_of(chart, "unsortedIndex"), 2);
        assert!(list_of(chart, "ticks").is_empty());
        // A built-in chart has no free colors, and the key is there.
        assert!(list_of(chart, "extraColors").is_empty());

        let series = list_of(chart, "series");
        assert_eq!(series.len(), 1);
        assert_eq!(
            keys(&series[0]),
            ["color", "key", "marker", "name", "points"]
        );
        assert_eq!(text_of(&series[0], "name"), "");
        let slices = object_of(chart, "slices");
        assert_eq!(
            keys(&slices),
            ["holds", "named", "other", "shares", "undrawn"]
        );
        assert_eq!(number_of(&slices, "other"), -1);
        assert!(list_of(&slices, "holds").is_empty());
        let shares: Vec<String> = list_of(&slices, "shares")
            .iter()
            .map(|share| share.value::<QString>().expect("text").to_string())
            .collect();
        assert_eq!(shares.len(), 3);
        assert!(shares[0].ends_with('%'), "{shares:?}");
        let named: Vec<bool> = list_of(&slices, "named")
            .iter()
            .map(|flag| flag.value::<bool>().expect("flag"))
            .collect();
        // Rent is nearly all of it; the 12 euros not sorted yet are under 5 %.
        assert_eq!(named, [true, false, false]);
        assert!(
            list_of(&slices, "undrawn")
                .iter()
                .all(|f| f.value::<bool>() == Some(false))
        );
        // Nothing is hidden in this book: an empty object.
        assert!(keys(&object_of(chart, "hidden")).is_empty());
        assert_eq!(text_of(&series[0], "key"), "spending");
        let points = list_of(&series[0], "points");
        assert_eq!(
            keys(&points[0]),
            ["color", "label", "marker", "minorUnits", "value"]
        );
        // Amounts are text; the drawing value is a number.
        assert_eq!(text_of(&points[0], "label"), "1600,00 €");
        assert_eq!(text_of(&points[0], "minorUnits"), "160000");
        assert_eq!(
            points[0]
                .value::<f64>()
                .or_else(|| object_of(&points[0], "value").value::<f64>()),
            Some(160_000.0)
        );
        // A slice takes the color of its place; the first four have a marker.
        let colors: Vec<i32> = points.iter().map(|p| number_of(p, "color")).collect();
        assert_eq!(colors, [0, 1, 2]);
        let markers: Vec<i32> = points.iter().map(|p| number_of(p, "marker")).collect();
        assert_eq!(markers, [0, 1, 2]);

        let table = object_of(chart, "table");
        assert_eq!(keys(&table), ["columns", "currency", "rows"]);
        assert_eq!(text_of(&table, "currency"), "EUR");
        let rows = list_of(&table, "rows");
        assert_eq!(rows.len(), 3);
        let cells = elements(&rows[0]).expect("a row");
        assert_eq!(cells.len(), 2);
        assert_eq!(
            cells[1].value::<QString>().expect("text").to_string(),
            "1600,00 €"
        );
    }

    #[test]
    fn an_average_reads_back_with_its_word_and_its_column() {
        // US1.13 (D-648): the word QML picks the total's sentence by, and
        // the column its table names.
        let mut asked = request("spending_by_category", "donut");
        asked.scope.average = "per-month".into();
        let view = view_of(&asked);
        let chart = &list_of(&view, "charts")[0];
        assert_eq!(text_of(chart, "per"), "per-month");
        let columns: Vec<String> = list_of(&object_of(chart, "table"), "columns")
            .iter()
            .map(|column| column.value::<QString>().expect("text").to_string())
            .collect();
        assert_eq!(columns, ["category", "per_month"]);
        // M6-B207 (#590, D-668): the book starts on 3 August, so 9 of the 12
        // months up to `TestLocale`'s 19 October are before it, and the
        // filter's notes say so the way FilterNotes.qml reads them.
        let notes = list_of(&object_of(&view, "filter"), "notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(
            keys(&notes[0]),
            ["before", "counted", "dimension", "id", "kind"]
        );
        assert_eq!(text_of(&notes[0], "kind"), "average-early");
        assert_eq!(text_of(&notes[0], "dimension"), "period");
        assert_eq!(text_of(&notes[0], "id"), "per-month");
        assert_eq!(number_of(&notes[0], "counted"), 12);
        assert_eq!(number_of(&notes[0], "before"), 9);
        // B-313: September to December on 19 October is not over, so the
        // average divides by the 2 months up to today, not all 4, and says
        // so the way FilterNotes.qml reads it. The book has transactions
        // before September, so nothing counts early.
        let mut so_far = request("spending_by_category", "donut");
        so_far.scope.average = "per-month".into();
        so_far.period = "2026-09-01..2026-12-31".into();
        let notes = list_of(&object_of(&view_of(&so_far), "filter"), "notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(text_of(&notes[0], "kind"), "average-so-far");
        assert_eq!(text_of(&notes[0], "dimension"), "period");
        assert_eq!(text_of(&notes[0], "id"), "per-month");
        assert_eq!(number_of(&notes[0], "counted"), 2);
        assert_eq!(number_of(&notes[0], "before"), 4);
        // B-313, round 4: a period that is not over and starts before the
        // book shows both notes, the divisor first, so "7 of the 10 months
        // this average counts" reads on from "divided by the 10 months up
        // to today, not by all 12".
        let mut both = request("spending_by_category", "donut");
        both.scope.average = "per-month".into();
        both.period = "2026-01-01..2026-12-31".into();
        let notes = list_of(&object_of(&view_of(&both), "filter"), "notes");
        // On 19 October this year counts 10 of its 12 months, and the
        // book's 3 August start leaves 7 of those 10 before it.
        let read: Vec<(String, i32, i32)> = notes
            .iter()
            .map(|note| {
                (
                    text_of(note, "kind"),
                    number_of(note, "counted"),
                    number_of(note, "before"),
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                ("average-so-far".to_string(), 10, 12),
                ("average-early".to_string(), 10, 7)
            ]
        );
        let plain = view_of(&request("spending_by_category", "donut"));
        assert_eq!(text_of(&list_of(&plain, "charts")[0], "per"), "");
        // A total names nothing.
        assert!(list_of(&object_of(&plain, "filter"), "notes").is_empty());
        // Only spending is averaged.
        let mut monthly = request("income_expense_by_month", "bar");
        monthly.scope.average = "per-month".into();
        assert_eq!(
            text_of(&list_of(&view_of(&monthly), "charts")[0], "per"),
            ""
        );
    }

    #[test]
    fn a_comparison_reads_back_as_a_second_series_with_its_columns_and_note() {
        // US3.1a (D-687): September next to August, the way ChartView.qml
        // and ChartTable.qml read it.
        let words = |list: &[QVariant]| -> Vec<String> {
            list.iter()
                .map(|cell| cell.value::<QString>().expect("text").to_string())
                .collect()
        };
        let mut asked = request("spending_by_category", "bar");
        asked.period = "last-month".into();
        asked.scope.compare = "previous_period".into();
        let view = view_of(&asked);
        let chart = &list_of(&view, "charts")[0];
        let series = list_of(chart, "series");
        let keys_of: Vec<String> = series.iter().map(|one| text_of(one, "key")).collect();
        assert_eq!(keys_of, ["spending", "previous_period"]);
        assert_eq!(number_of(&series[1], "color"), 1);
        let points = list_of(&series[1], "points");
        assert_eq!(text_of(&points[0], "label"), "800,00 €");
        assert_eq!(text_of(&points[1], "minorUnits"), "0");
        let table = object_of(chart, "table");
        assert_eq!(
            words(&list_of(&table, "columns")),
            [
                "category",
                "total",
                "previous_period",
                "change",
                "change_percent"
            ]
        );
        let rows = list_of(&table, "rows");
        assert_eq!(
            words(&elements(&rows[0]).expect("a row")),
            ["Rent", "800,00 €", "800,00 €", "0,00 €", "0,0 %"]
        );
        // Groceries were not bought in August: no percent of nothing.
        assert_eq!(words(&elements(&rows[1]).expect("a row"))[4], "");
        // How each row changed and the total row, as `ChartTable.qml` reads
        // them (D-760): one mark per row, and a total with the table's
        // columns.
        let compared = object_of(chart, "compared");
        assert_eq!(keys(&compared), ["marks", "total", "totalMark"]);
        let marks = list_of(&compared, "marks");
        assert_eq!(marks.len(), rows.len());
        assert_eq!(keys(&marks[0]), ["direction", "reach", "tone"]);
        assert_eq!(text_of(&marks[0], "direction"), "same");
        assert_eq!(text_of(&marks[0], "tone"), "same");
        assert_eq!(number_of(&marks[0], "reach"), 0);
        assert_eq!(text_of(&marks[1], "direction"), "up");
        assert_eq!(text_of(&marks[1], "tone"), "bad");
        assert_eq!(number_of(&marks[1], "reach"), 4);
        let total = words(&list_of(&compared, "total"));
        assert_eq!(total.len(), 5);
        assert_eq!(total[0], "");
        let total_mark = object_of(&compared, "totalMark");
        assert_eq!(keys(&total_mark), ["direction", "reach", "tone"]);
        // August has transactions: nothing is before the first one.
        assert!(list_of(&object_of(&view, "filter"), "notes").is_empty());
        // The average of June to August: June and July are before the
        // book's first transaction on 3 August, and the note says so.
        asked.scope.compare = "average-3".into();
        let view = view_of(&asked);
        let notes = list_of(&object_of(&view, "filter"), "notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(text_of(&notes[0], "kind"), "compare-early");
        assert_eq!(text_of(&notes[0], "id"), "average-3");
        assert_eq!(number_of(&notes[0], "counted"), 3);
        assert_eq!(number_of(&notes[0], "before"), 2);
        let chart = &list_of(&view, "charts")[0];
        assert_eq!(text_of(&list_of(chart, "series")[1], "key"), "average_3");
        // A pie has no place for a second bar: it is drawn as before.
        let mut pie = asked.clone();
        pie.kind = "pie".into();
        let view = view_of(&pie);
        assert_eq!(list_of(&list_of(&view, "charts")[0], "series").len(), 1);
        assert!(list_of(&object_of(&view, "filter"), "notes").is_empty());
    }

    #[test]
    fn a_monthly_chart_has_an_axis_and_series_that_read_back() {
        let view = view_of(&request("income_expense_by_month", "bar"));
        let chart = &list_of(&view, "charts")[0];
        assert!(!flag_of(chart, "round"));
        assert_eq!(number_of(chart, "unsortedIndex"), -1);
        // Only a round chart has anything to say about slices.
        let slices = object_of(chart, "slices");
        assert!(list_of(&slices, "shares").is_empty());
        assert_eq!(number_of(&slices, "other"), -1);
        let series = list_of(chart, "series");
        let keys_of: Vec<String> = series.iter().map(|s| text_of(s, "key")).collect();
        assert_eq!(keys_of, ["income", "expenses"]);
        assert_eq!(number_of(&series[1], "color"), 1);
        let ticks = list_of(chart, "ticks");
        assert_eq!(keys(&ticks[0]), ["label", "minorUnits", "value"]);
        assert_eq!(text_of(&ticks[0], "minorUnits"), "0");
        assert_eq!(text_of(&ticks[1], "minorUnits"), "50000");
        assert_eq!(text_of(&ticks[1], "label"), "500,00 €");
        // Twelve months, also those in which nothing happened.
        assert_eq!(number_of(chart, "count"), 12);
        assert_eq!(list_of(&series[0], "points").len(), 12);
    }

    #[test]
    fn an_empty_book_gives_no_charts() {
        let empty = Book::create_in_memory().expect("book created");
        let result = charts::charts(&empty, &TestLocale, &request("spending_by_category", "bar"));
        let view = view_object(&result);
        assert!(flag_of(&view, "empty"));
        assert!(list_of(&view, "charts").is_empty());
    }

    #[test]
    fn a_currency_parameter_is_shown_as_its_code() {
        // B-493: the mixed-currency banner names both currencies.
        let eur = kassensturz_core::CurrencyCode::new("EUR").unwrap();
        let usd = kassensturz_core::CurrencyCode::new("USD").unwrap();
        for (currency, code) in [(eur, "EUR"), (usd, "USD")] {
            let shown = param_text(
                "first_currency",
                &kassensturz_core::ErrorParam::Currency(currency),
                "report.formula-mixed-currencies",
            );
            assert_eq!(shown, code);
        }
    }

    #[test]
    fn a_kind_the_dataset_cannot_show_is_an_error_object() {
        let view = view_of(&request("spending_by_category", "line"));
        assert_eq!(keys(&view), ["error"]);
        let error = object_of(&view, "error");
        assert_eq!(text_of(&error, "code"), "charts.kind-not-supported");
        assert_eq!(text_of(&error, "kind"), "line");
    }

    #[test]
    fn a_name_that_is_not_fixed_is_a_mistake_in_the_screen() {
        for bad in [
            Request {
                dataset: "balance".into(),
                ..request("x", "bar")
            },
            Request {
                kind: "radar".into(),
                ..request("spending_by_category", "bar")
            },
            Request {
                period: "forever".into(),
                ..request("spending_by_category", "bar")
            },
            Request {
                grouping: "some".into(),
                ..request("spending_by_category", "bar")
            },
        ] {
            let view = view_of(&bad);
            assert_eq!(
                text_of(&object_of(&view, "error"), "code"),
                "charts.bad-request",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn the_exact_amount_and_the_shown_text_are_kept_apart() {
        // The text is for the user's locale; the exact amount is plain
        // digits that no locale changes.
        let view = view_of(&request("spending_by_category", "bar"));
        let chart = &list_of(&view, "charts")[0];
        let points = list_of(&list_of(chart, "series")[0], "points");
        let exact: Vec<String> = points.iter().map(|p| text_of(p, "minorUnits")).collect();
        assert_eq!(exact, ["160000", "5320", "1234"]);
    }

    fn category_id(book: &Book, name: &str) -> kassensturz_core::AccountId {
        book.categories()
            .expect("categories")
            .into_iter()
            .find(|entry| entry.category.name == name)
            .expect("category")
            .category
            .id
    }

    fn view_with(book: &Book, request: &Request) -> QVariant {
        view_object(&charts::charts(book, &TestLocale, request))
    }

    #[test]
    fn the_hidden_note_reads_back_and_show_hidden_takes_it_away() {
        let mut book = book();
        let rent = category_id(&book, "Rent");
        book.set_hidden_categories(&[rent]).expect("hidden");
        let mut asked = request("spending_by_category", "pie");
        let view = view_with(&book, &asked);
        let chart = &list_of(&view, "charts")[0];
        let hidden = object_of(chart, "hidden");
        assert_eq!(keys(&hidden), ["first", "more", "total"]);
        assert_eq!(text_of(&hidden, "first"), "Rent");
        assert_eq!(number_of(&hidden, "more"), 0);
        assert_eq!(text_of(&hidden, "total"), "1600,00 €");
        // The chart and its table hold what is shown.
        assert_eq!(text_of(chart, "total"), "65,54 €");
        assert_eq!(number_of(chart, "count"), 2);
        asked.show_hidden = true;
        let view = view_with(&book, &asked);
        let chart = &list_of(&view, "charts")[0];
        assert!(keys(&object_of(chart, "hidden")).is_empty());
        assert_eq!(number_of(chart, "count"), 3);
    }

    #[test]
    fn columns_are_the_rows_and_the_series_and_a_shared_category_is_named() {
        let book = book();
        let groceries = category_id(&book, "Groceries");
        let rent = category_id(&book, "Rent");
        let mut asked = request("spending_by_category", "pie");
        asked.columns = vec![
            ("Home".into(), vec![rent.to_string()], String::new()),
            (
                "Both".into(),
                vec![
                    groceries.to_string(),
                    rent.to_string(),
                    "no-such-category".into(),
                ],
                String::new(),
            ),
        ];
        let view = view_with(&book, &asked);
        assert_eq!(number_of(&view, "missing"), 1);
        let chart = &list_of(&view, "charts")[0];
        let names: Vec<String> = list_of(chart, "categories")
            .iter()
            .map(|name| name.value::<QString>().expect("text").to_string())
            .collect();
        assert_eq!(names, ["Both", "Home"]);
        let shared = list_of(&view, "shared");
        assert_eq!(shared.len(), 1);
        assert_eq!(text_of(&shared[0], "category"), "Rent");
        let columns: Vec<String> = list_of(&shared[0], "columns")
            .iter()
            .map(|name| name.value::<QString>().expect("text").to_string())
            .collect();
        assert_eq!(columns, ["Home", "Both"]);
        // Each column's figure for its card on the board, in the order of the
        // columns, one text per currency.
        let totals = list_of(&view, "totals");
        assert_eq!(totals.len(), 2);
        assert_eq!(text_of(&totals[0], "column"), "Home");
        assert_eq!(text_of(&totals[1], "column"), "Both");
        for total in &totals {
            let amounts = list_of(total, "amounts");
            assert_eq!(amounts.len(), 1);
            let amount = amounts[0].value::<QString>().expect("text").to_string();
            assert!(!amount.is_empty());
        }
        // The same columns month by month, as lines.
        let mut lines = asked.clone();
        lines.kind = "line".into();
        let view = view_with(&book, &lines);
        assert!(!flag_of(&view, "empty"));
        assert_eq!(list_of(&view, "shared").len(), 1);
    }

    #[test]
    fn a_formula_column_with_a_relative_period_is_shown_not_refused() {
        // B-351: "last month" of the first month is before the chart's
        // period, which the book is read for.
        let book = book();
        for formula in ["Groceries@\"last month\"", "Groceries@\"last 90 days\""] {
            let mut asked = request("spending_by_category", "pie");
            asked.columns = vec![("Col".into(), Vec::new(), formula.into())];
            let view = view_with(&book, &asked);
            assert!(!keys(&view).contains(&"error".to_owned()), "{formula}");
            assert_eq!(list_of(&view, "totals").len(), 1, "{formula}");
        }
    }

    #[test]
    fn an_unknown_name_in_a_formula_column_reads_back_with_its_name() {
        // B-479: the preview banner needs the name the mistake is about.
        let book = book();
        let mut asked = request("spending_by_category", "pie");
        asked.columns = vec![("Col".into(), Vec::new(), "'No Such Category'".into())];
        let view = view_with(&book, &asked);
        let error = object_of(&view, "error");
        assert_eq!(text_of(&error, "code"), "report.formula-unknown-name");
        assert_eq!(text_of(&error, "name"), "No Such Category");
    }

    #[test]
    fn groups_and_series_of_a_document_reach_the_chart_and_unknown_ids_are_counted() {
        let mut book = book();
        let food = category_id(&book, "Groceries");
        let rent = category_id(&book, "Rent");
        let household = book
            .add_category_group(
                "Household",
                kassensturz_core::GroupKind::Expense,
                &[kassensturz_core::GroupMember::Category(food)],
            )
            .expect("group");
        let mut asked = request("spending_by_category", "pie");
        asked.grouping = "groups".into();
        asked.groups = vec![
            household.to_string(),
            "no-such-group".into(),
            rent.to_string(),
        ];
        let view = view_with(&book, &asked);
        // A category's ID is not a group, and the other is unknown.
        assert_eq!(number_of(&view, "missing"), 2);
        let chart = &list_of(&view, "charts")[0];
        let names: Vec<String> = list_of(chart, "categories")
            .iter()
            .map(|name| name.value::<QString>().expect("text").to_string())
            .collect();
        assert_eq!(names, ["Rent", "Household", ""]);

        // The same groups are ignored by a grouping that doesn't show them.
        asked.grouping = "each".into();
        let view = view_with(&book, &asked);
        assert_eq!(number_of(&view, "missing"), 0);
        assert_eq!(number_of(&list_of(&view, "charts")[0], "count"), 3);

        // Series of a chart over time are named by the book.
        let mut over_time = request("category_over_time", "line");
        over_time.series = vec![rent.to_string(), household.to_string()];
        let view = view_with(&book, &over_time);
        let chart = &list_of(&view, "charts")[0];
        let series = list_of(chart, "series");
        let keys_of: Vec<String> = series.iter().map(|s| text_of(s, "key")).collect();
        assert_eq!(keys_of, ["series-0", "series-1"]);
        let named: Vec<String> = series.iter().map(|s| text_of(s, "name")).collect();
        assert_eq!(named, ["Rent", "Household"]);
        assert_eq!(number_of(chart, "count"), 12);
    }

    #[test]
    fn a_typed_range_reaches_the_chart_with_the_books_first_day_as_an_open_start() {
        let book = book();
        let total = |period: &str| {
            let mut asked = request("spending_by_category", "bar");
            asked.show_hidden = true;
            asked.period = period.into();
            let view = view_with(&book, &asked);
            list_of(&view, "charts")
                .first()
                .map(|chart| text_of(chart, "total"))
        };
        let everything = total("last-12-months");
        // The book has spending in August and September 2026 only.
        assert_eq!(total("..2026-09-30"), everything);
        assert_eq!(total("2026-08-01..2026-09-30"), everything);
        assert_eq!(total("2026-08-01.."), everything);
        let september = total("2026-09-01..2026-09-30");
        assert!(september.is_some() && september != everything);
        assert_eq!(total("2026-09-01.."), september);
        assert_eq!(total("..2026-07-31"), None);
        // A range that is no period is refused, not shown as something else.
        let mut asked = request("spending_by_category", "bar");
        asked.period = "2026-09-30..2026-09-01".into();
        let shown = charts::charts(&book, &TestLocale, &asked);
        assert!(shown.is_err());
    }

    /// Rolling periods (D-644, D-645) reach the chart through the same
    /// resolver as every other figure, seen from `TestLocale`'s today, the
    /// 19 October 2026.
    #[test]
    fn a_rolling_period_reaches_the_chart_with_the_days_it_names() {
        let book = book();
        let total = |period: &str| {
            let mut asked = request("spending_by_category", "bar");
            asked.show_hidden = true;
            asked.period = period.into();
            let view = view_with(&book, &asked);
            list_of(&view, "charts")
                .first()
                .map(|chart| text_of(chart, "total"))
        };
        // The book has spending on the 3rd of August and of September 2026.
        let everything = total("last-12-months");
        let september = total("2026-09-01..2026-09-30");
        assert!(september.is_some() && september != everything);
        assert_eq!(total("last-2-complete-months"), everything);
        assert_eq!(total("last-1-complete-months"), september);
        assert_eq!(total("last-2-months"), september);
        assert_eq!(total("last-salary-month-3"), september);
        assert_eq!(total("last-salary-month-20"), september);
        // The salary month from the 4th leaves the 3rd of September out.
        assert_eq!(total("last-salary-month-4"), None);
        assert_eq!(total("this-salary-month-3"), None);
        let mut asked = request("spending_by_category", "bar");
        asked.period = "this-salary-month-32".into();
        assert!(charts::charts(&book, &TestLocale, &asked).is_err());
    }

    #[test]
    fn the_chosen_categories_limit_a_chart_and_a_table_and_unknown_ones_are_counted() {
        let book = book();
        let rent = category_id(&book, "Rent");
        let mut asked = request("spending_by_category", "pie");
        asked.categories = vec![rent.to_string(), "no-such-category".into()];
        let view = view_with(&book, &asked);
        assert_eq!(number_of(&view, "missing"), 1);
        let chart = &list_of(&view, "charts")[0];
        assert_eq!(number_of(chart, "count"), 1);
        assert_eq!(text_of(chart, "total"), "1600,00 €");
        // The table shows what the chart shows.
        let rows = list_of(&object_of(chart, "table"), "rows");
        assert_eq!(rows.len(), 1);
        asked.categories = Vec::new();
        let view = view_with(&book, &asked);
        assert_eq!(number_of(&view, "missing"), 0);
        assert_eq!(number_of(&list_of(&view, "charts")[0], "count"), 3);
    }

    #[test]
    fn two_groups_that_share_a_category_are_refused_for_a_pie_and_allowed_as_bars() {
        let mut book = book();
        let food = category_id(&book, "Groceries");
        let kind = kassensturz_core::GroupKind::Expense;
        let member = kassensturz_core::GroupMember::Category(food);
        let first = book
            .add_category_group("A", kind, &[member])
            .expect("group");
        let second = book
            .add_category_group("B", kind, &[member])
            .expect("group");
        let mut asked = request("spending_by_category", "pie");
        asked.grouping = "groups".into();
        asked.groups = vec![first.to_string(), second.to_string()];
        let view = view_with(&book, &asked);
        assert_eq!(
            text_of(&object_of(&view, "error"), "code"),
            "report.groups-overlap"
        );
        asked.kind = "bar".into();
        let view = view_with(&book, &asked);
        assert!(keys(&view).contains(&"charts".to_owned()));
    }

    #[test]
    fn net_worth_and_cash_flow_read_back_the_way_qml_reads_them() {
        // Net worth over twelve months: nothing until July, then what the
        // checking account holds (1700,00 in August, 3334,46 from September
        // on).
        let view = view_of(&request("net_worth_over_time", "line"));
        let chart = &list_of(&view, "charts")[0];
        assert_eq!(text_of(chart, "dataset"), "net_worth_over_time");
        assert_eq!(number_of(chart, "count"), 12);
        assert!(!flag_of(chart, "round"));
        let series = list_of(chart, "series");
        assert_eq!(series.len(), 1);
        assert_eq!(text_of(&series[0], "key"), "net_worth");
        let worth: Vec<String> = list_of(&series[0], "points")
            .iter()
            .map(|point| text_of(point, "minorUnits"))
            .collect();
        assert_eq!(worth[7..], ["0", "0", "170000", "333446", "333446"][..]);
        assert_eq!(text_of(chart, "total"), "3334,46 €");
        let table = object_of(chart, "table");
        let columns: Vec<String> = list_of(&table, "columns")
            .iter()
            .map(|name| name.value::<QString>().expect("text").to_string())
            .collect();
        assert_eq!(columns, ["month", "assets", "liabilities", "net_worth"]);
        // The table of the same dataset, as a table asks for it.
        let as_table = view_of(&request("net_worth_over_time", "bar"));
        assert_eq!(list_of(&list_of(&as_table, "charts")[0], "series").len(), 1);

        // Cash flow: money in and out as two series of bars.
        let view = view_of(&request("cash_flow_by_month", "bar"));
        let chart = &list_of(&view, "charts")[0];
        let keys_of: Vec<String> = list_of(chart, "series")
            .iter()
            .map(|series| text_of(series, "key"))
            .collect();
        assert_eq!(keys_of, ["money_in", "money_out"]);
        assert_eq!(text_of(chart, "total"), "3334,46 €");
        let table = object_of(chart, "table");
        let rows = list_of(&table, "rows");
        assert_eq!(rows.len(), 12);
        // September, the second to last row: start 1700,00, in 2500,00, out
        // 865,54, starting balances 0, end 3334,46.
        let cells: Vec<String> = elements(&rows[10])
            .expect("a row")
            .iter()
            .map(|cell| cell.value::<QString>().expect("text").to_string())
            .collect();
        assert_eq!(
            cells[1..],
            ["1700,00 €", "2500,00 €", "865,54 €", "0,00 €", "3334,46 €"][..]
        );
        // A kind the dataset cannot show is an error the screen can read.
        let view = view_of(&request("cash_flow_by_month", "pie"));
        assert_eq!(
            text_of(&object_of(&view, "error"), "code"),
            "charts.kind-not-supported"
        );
    }

    #[test]
    fn the_balances_are_a_table_by_account_or_by_kind() {
        let mut asked = request("account_balances", "bar");
        asked.period = "today".into();
        let view = view_of(&asked);
        let chart = &list_of(&view, "charts")[0];
        let rows = list_of(&object_of(chart, "table"), "rows");
        let cells = |row: &QVariant| -> Vec<String> {
            elements(row)
                .expect("a row")
                .iter()
                .map(|cell| cell.value::<QString>().expect("text").to_string())
                .collect()
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(cells(&rows[0]), ["Checking account", "have", "3334,46 €"]);
        assert_eq!(text_of(chart, "total"), "3334,46 €");
        asked.grouping = "account-kind".into();
        let view = view_of(&asked);
        let chart = &list_of(&view, "charts")[0];
        let rows = list_of(&object_of(chart, "table"), "rows");
        let kinds: Vec<String> = rows.iter().map(|row| cells(row)[0].clone()).collect();
        assert_eq!(kinds, ["have", "owe", "worth"]);
        // A grouping that is not fixed is a mistake in the screen.
        asked.grouping = "someday".into();
        let view = view_of(&asked);
        assert_eq!(
            text_of(&object_of(&view, "error"), "code"),
            "charts.bad-request"
        );
    }

    #[test]
    fn the_datasets_of_the_balances_ignore_what_only_spending_uses() {
        // Columns decide what a chart shows (D-339), so they win over any
        // dataset; without them the balances are read.
        let mut asked = request("net_worth_over_time", "line");
        asked.show_hidden = true;
        asked.groups = vec!["no-such-group".into()];
        let view = view_of(&asked);
        assert_eq!(number_of(&view, "missing"), 0);
        assert!(!flag_of(&view, "empty"));
    }

    /// The money flow of the test book, read back as `FlowChart.qml` reads
    /// it (US7, #821): one chart of kind `flow`, the nodes and bands placed
    /// in whole millionths and every amount as text.
    #[test]
    fn the_money_flow_reads_back_the_way_qml_reads_it() {
        let view = view_of(&request("money_flow", "flow"));
        assert!(!flag_of(&view, "empty"));
        let shown = list_of(&view, "charts");
        assert_eq!(shown.len(), 1);
        let chart = &shown[0];
        assert_eq!(text_of(chart, "kind"), "flow");
        assert_eq!(text_of(chart, "dataset"), "money_flow");
        assert_eq!(
            keys(chart),
            [
                "bands",
                "columns",
                "currency",
                "dataset",
                "elsewhere",
                "kind",
                "nodes",
                "total",
                "whole"
            ]
        );
        assert_eq!(number_of(chart, "whole"), 1_000_000);
        assert_eq!(number_of(chart, "columns"), 3);
        assert_eq!(text_of(chart, "total"), "5000,00 €");
        let nodes = list_of(chart, "nodes");
        let kinds: Vec<String> = nodes.iter().map(|n| text_of(n, "kind")).collect();
        assert_eq!(kinds[0], "middle");
        for kind in ["category", "unsorted", "left-over"] {
            assert!(kinds.iter().any(|k| k == kind), "{kinds:?}");
        }
        assert_eq!(nodes.len(), 6, "{kinds:?}");
        assert_eq!(
            keys(&nodes[0]),
            [
                "account", "category", "column", "height", "holds", "kind", "label", "name", "y"
            ]
        );
        let bands = list_of(chart, "bands");
        assert_eq!(bands.len(), 5);
        assert_eq!(
            keys(&bands[0]),
            [
                "assumed",
                "from",
                "label",
                "returned",
                "thickness",
                "to",
                "yFrom",
                "yTo"
            ]
        );
        assert!(bands.iter().all(|b| text_of(b, "returned").is_empty()));
        // Nothing in this book is assumed: the text is empty (#1035).
        assert!(bands.iter().all(|b| text_of(b, "assumed").is_empty()));
        // The largest band is the salary into the middle node: 5,000.00.
        assert_eq!(text_of(&bands[0], "label"), "5000,00 €");
        // Left over: 5,000.00 less 1,600.00, 53.20 and 12.34.
        let left = nodes
            .iter()
            .find(|n| text_of(n, "kind") == "left-over")
            .expect("left over");
        assert_eq!(text_of(left, "label"), "3334,46 €");
        // The places only place marks: inside the chart's height.
        for node in &nodes {
            let (y, height) = (number_of(node, "y"), number_of(node, "height"));
            assert!(y >= 0 && y + height <= 1_000_000, "{y} {height}");
        }
        // Sub-categories and payees reach the chart as columns.
        let mut asked = request("money_flow", "flow");
        asked.scope.flow.payees = true;
        asked.scope.flow.sub_categories = true;
        let view = view_of(&asked);
        let wide = &list_of(&view, "charts")[0];
        assert_eq!(number_of(wide, "columns"), 7);
        // The accounts get a column between the middle and the sides, each
        // account node says which account it is.
        let mut asked = request("money_flow", "flow");
        asked.scope.flow.accounts = true;
        let view = view_of(&asked);
        let accounts = &list_of(&view, "charts")[0];
        let nodes = list_of(accounts, "nodes");
        let named: Vec<String> = nodes
            .iter()
            .filter(|node| text_of(node, "kind") == "account")
            .map(|node| text_of(node, "account"))
            .collect();
        assert!(!named.is_empty(), "no account node");
        assert!(named.iter().all(|id| !id.is_empty()), "{named:?}");
        assert!(number_of(accounts, "columns") >= 3);
    }

    /// The candles of the checking account over the last 12 months (US4.10),
    /// read back as `ChartView.qml` reads them: a candle per month, the four
    /// series in their order with text labels and drawing values, and value
    /// marks around the balances.
    #[test]
    fn candles_read_back_the_way_qml_reads_them() {
        let view = view_of(&request("cash_flow_by_month", "candlestick"));
        let shown = list_of(&view, "charts");
        assert_eq!(shown.len(), 1);
        let chart = &shown[0];
        assert_eq!(text_of(chart, "kind"), "candlestick");
        assert_eq!(text_of(chart, "dataset"), "cash_flow_by_month");
        assert!(!flag_of(chart, "round"));
        // Twelve months touched by the last 12 months, one candle each.
        let candles = number_of(chart, "count");
        assert!((12..=13).contains(&candles), "{candles}");
        let series = list_of(chart, "series");
        let names: Vec<String> = series.iter().map(|s| text_of(s, "key")).collect();
        assert_eq!(names, ["start", "highest", "lowest", "end"]);
        let units = |at: usize| -> Vec<String> {
            series
                .iter()
                .map(|one| text_of(&list_of(one, "points")[at], "minorUnits"))
                .collect()
        };
        for one in &series {
            let points = list_of(one, "points");
            assert_eq!(points.len(), usize::try_from(candles).unwrap());
            assert_eq!(
                keys(&points[0]),
                ["color", "label", "marker", "minorUnits", "value"]
            );
            assert!(!text_of(&points[0], "label").is_empty());
        }
        // August: 2,500.00 came in and 800.00 went out on the 3rd. Only the
        // end of that day counts (D-718), so the highest is 1,700.00, not
        // 2,500.00. September: more out on its 3rd, all on one day.
        let all: Vec<Vec<String>> = (0..usize::try_from(candles).unwrap()).map(units).collect();
        let august = all
            .iter()
            .position(|four| four[0] == "0" && four[3] == "170000")
            .expect("the August candle");
        assert_eq!(all[august], ["0", "170000", "0", "170000"]);
        assert_eq!(all[august + 1], ["170000", "333446", "170000", "333446"]);
        let label = text_of(&list_of(&series[1], "points")[august], "label");
        assert_eq!(label, "1700,00 €");
        assert_eq!(list_of(&object_of(chart, "table"), "columns").len(), 5);
        assert!(list_of(chart, "ticks").len() >= 2);
    }

    #[test]
    fn a_chosen_candle_length_reaches_the_chart() {
        // Q-498: the last 12 months draw a candle per month by themselves; a
        // chart set to a candle per week draws one for each week instead,
        // and the first opens and the last closes on the same balances.
        let count = |candle: &str| {
            let mut asked = request("cash_flow_by_month", "candlestick");
            asked.scope.candle = candle.into();
            let view = view_of(&asked);
            let chart = list_of(&view, "charts").remove(0);
            let series = list_of(&chart, "series");
            let units =
                |at: usize, of: usize| text_of(&list_of(&series[of], "points")[at], "minorUnits");
            let last = usize::try_from(number_of(&chart, "count")).unwrap() - 1;
            (number_of(&chart, "count"), units(0, 0), units(last, 3))
        };
        let (months, open, close) = count("");
        assert!((12..=13).contains(&months), "{months}");
        let (weeks, week_open, week_close) = count("week");
        assert!((52..=54).contains(&weeks), "{weeks}");
        assert_eq!((week_open, week_close), (open.clone(), close.clone()));
        assert_eq!(count("month").0, months);
        // A word the scope doesn't know is read as automatic.
        assert_eq!(
            crate::scope::Scope::from_text(r#"{"candle": "year"}"#).candle,
            ""
        );
        assert_eq!(
            crate::scope::Scope::from_text(r#"{"candle": "week"}"#).candle,
            "week"
        );
    }

    #[test]
    fn every_column_of_the_tables_of_the_accounts_has_a_name_on_screen() {
        // A column the screen has no words for would show its fixed name.
        let table = include_str!("../qml/ChartTable.qml");
        for (dataset, kind, grouping) in [
            ("account_balances", "bar", "each"),
            ("account_balances", "bar", "account-kind"),
            ("net_worth_over_time", "line", "each"),
            ("cash_flow_by_month", "bar", "each"),
            ("cash_flow_by_month", "candlestick", "each"),
        ] {
            let mut asked = request(dataset, kind);
            asked.grouping = grouping.into();
            let view = view_of(&asked);
            let chart = &list_of(&view, "charts")[0];
            for column in list_of(&object_of(chart, "table"), "columns") {
                let name = column.value::<QString>().expect("text").to_string();
                assert!(
                    table.contains(&format!("\"{name}\":")),
                    "{name} of {dataset} needs a title in ChartTable.qml"
                );
            }
        }
    }

    /// A custom chart with a level and dots over its bars, made from the real
    /// output of the monthly dataset on the book, read back as QML reads it
    /// (M6e.2).
    #[test]
    fn the_layers_of_a_custom_chart_read_back_the_way_qml_reads_them() {
        use crate::charts::QuickCharts;
        use crate::format::Locale;
        use kassensturz_charts::{ChartProvider, custom_chart};
        use kassensturz_report::spec::{
            Aggregate, Channel, ChartSpec, Encoding, FieldType, FlatTable, Layer, Mark, MarkKind,
            TimeUnit, spec_dataset,
        };
        use kassensturz_report::{Filter, Source};

        let book = book();
        let locale = TestLocale;
        let text = charts::AppText::new(&book, &locale);
        let period = charts::period(&book, "last-12-months", locale.today()).expect("period");
        let source = Source::read(&book, period).expect("source");
        let results =
            kassensturz_report::income_expense_by_month(&source, period, &Filter::default())
                .expect("dataset");
        let table = FlatTable::from_monthly(&results[0]);
        let ds = spec_dataset("income_expense_by_month").expect("dataset");
        let field = |name: &str| ds.field(name).expect("field");
        let month = || {
            Encoding::new(
                Channel::X,
                field("month"),
                FieldType::Temporal,
                None,
                None,
                Some(TimeUnit::YearMonth),
                None,
            )
            .expect("encoding")
        };
        let y = |name: &str, aggregate| {
            Encoding::new(
                Channel::Y,
                field(name),
                FieldType::Quantitative,
                None,
                aggregate,
                None,
                None,
            )
            .expect("encoding")
        };
        let layer =
            |kind, encodings| Layer::new(Mark::plain(kind), encodings, Vec::new()).expect("layer");
        let spec = ChartSpec::new(
            ds,
            None,
            None,
            None,
            Vec::new(),
            Vec::new(),
            vec![
                layer(MarkKind::Bar, vec![month(), y("net", None)]),
                layer(MarkKind::Rule, vec![y("net", Some(Aggregate::Mean))]),
                layer(MarkKind::Point, vec![month(), y("income", None)]),
            ],
        )
        .expect("spec");
        let custom = custom_chart(&spec, &table, &text)
            .expect("drawn")
            .expect("something to show");
        let prepared = QuickCharts.prepare(&custom.chart).expect("prepared");
        let chart = chart_object(&custom.chart, &prepared);
        let overlays = list_of(&chart, "overlays");
        assert_eq!(overlays.len(), 2);
        assert_eq!(text_of(&overlays[0], "mark"), "rule-level");
        assert_eq!(text_of(&overlays[1], "mark"), "point");
        let level_series = list_of(&overlays[0], "series");
        assert_eq!(keys(&level_series[0]), ["color", "items", "marker", "name"]);
        let level = list_of(&level_series[0], "items");
        assert_eq!(
            keys(&level[0]),
            ["category", "hasValue", "label", "size", "text", "value"]
        );
        // A level runs across the chart: no category, but a value.
        assert_eq!(number_of(&level[0], "category"), -1);
        assert!(flag_of(&level[0], "hasValue"));
        assert!(!text_of(&level[0], "label").is_empty());
        let dots = list_of(&list_of(&overlays[1], "series")[0], "items");
        assert_eq!(dots.len(), custom.chart.categories.len());
        assert_eq!(number_of(&dots[1], "category"), 1);
        // The overlay's series have palette colors after the chart's own.
        let own = list_of(&chart, "series");
        assert_eq!(number_of(&own[0], "color"), 0);
        assert_eq!(number_of(&level_series[0], "color"), 1);
        // Every column of its table has a title on screen.
        let titles = include_str!("../qml/ChartTable.qml");
        for column in list_of(&object_of(&chart, "table"), "columns") {
            let name = column.value::<QString>().expect("text").to_string();
            assert!(
                titles.contains(&format!("\"{name}\":")),
                "{name} needs a title in ChartTable.qml"
            );
        }
        // A built-in chart has an empty list, not a missing key.
        let built_in = view_of(&request("spending_by_category", "bar"));
        assert!(list_of(&list_of(&built_in, "charts")[0], "overlays").is_empty());
    }

    /// A hand-written description of the monthly dataset: bars of what came
    /// in, a title and a line at the mean.
    const MONTHLY: &str = r#"{
      "title": "Money in",
      "description": "What came in each month",
      "data": {"name": "income_expense_by_month"},
      "layer": [
        {"mark": "bar", "encoding": {
          "x": {"field": "month", "type": "temporal", "timeUnit": "yearmonth"},
          "y": {"field": "income", "type": "quantitative"}}},
        {"mark": "rule", "encoding": {
          "y": {"field": "income", "type": "quantitative", "aggregate": "mean"}}}
      ]}"#;

    fn custom(spec: &str, partial: bool) -> Request {
        Request {
            period: "last-12-months".into(),
            custom: Some(charts::Custom {
                spec: spec.into(),
                partial,
                ..charts::Custom::default()
            }),
            ..Request::default()
        }
    }

    /// The description is read by the real parser, the dataset is the real
    /// one made from the book, and the renderer draws it: the chart reads
    /// back the way QML reads it, with the title of the description.
    #[test]
    fn a_custom_chart_is_drawn_from_its_description_and_the_books_real_data() {
        let view = view_of(&custom(MONTHLY, false));
        assert!(!flag_of(&view, "empty"));
        assert_eq!(text_of(&view, "title"), "Money in");
        assert_eq!(text_of(&view, "description"), "What came in each month");
        let shown = list_of(&view, "charts");
        assert_eq!(shown.len(), 1);
        let chart = &shown[0];
        assert_eq!(text_of(chart, "dataset"), "income_expense_by_month");
        assert_eq!(text_of(chart, "currency"), "EUR");
        // The two months with a salary: 2 x 2,500.00.
        let series = list_of(chart, "series");
        let points = list_of(&series[0], "points");
        // Every month of the period is a point; two of them hold the salary.
        assert_eq!(points.len(), 12);
        let paid: Vec<String> = points
            .iter()
            .map(|point| text_of(point, "minorUnits"))
            .filter(|units| units != "0")
            .collect();
        assert_eq!(paid, ["250000", "250000"]);
        assert_eq!(list_of(chart, "overlays").len(), 1);
    }

    /// B-340: a custom chart's mean is rounded in the book's own rounding
    /// mode (D-027). The two salaries over twelve months are 416.666… a
    /// month: 416.67 rounded half away from zero, 416.66 toward zero.
    #[test]
    fn a_custom_charts_mean_is_rounded_as_the_book_rounds() {
        let level = |book: &Book| -> String {
            let result = charts::charts(book, &TestLocale, &custom(MONTHLY, false));
            let view = view_object(&result);
            let chart = &list_of(&view, "charts")[0];
            let overlays = list_of(chart, "overlays");
            let series = list_of(&overlays[0], "series");
            let item = &list_of(&series[0], "items")[0];
            format!("{} {}", text_of(item, "label"), text_of(item, "text"))
        };
        let half_up = level(&book());
        assert!(half_up.contains("416,67"), "{half_up}");
        let mut toward_zero = book();
        toward_zero
            .set_rounding_mode(kassensturz_core::RoundingMode::TowardZero)
            .expect("rounding set");
        let cut = level(&toward_zero);
        assert!(cut.contains("416,66"), "{cut}");
    }

    /// Every ready example of the help page and the "Insert an example"
    /// menu (US4.11, D-720) draws from the book's real data, as the screen
    /// asks for it, with its own title and no part left out.
    #[test]
    fn every_ready_example_draws_from_the_book() {
        for example in kassensturz_report::spec::SPEC_EXAMPLES {
            let view = view_of(&custom(example.text, false));
            let shown = list_of(&view, "charts");
            assert!(!shown.is_empty(), "{} drew nothing", example.key);
            assert!(!text_of(&view, "title").is_empty(), "{}", example.key);
            for chart in &shown {
                assert_eq!(
                    text_of(chart, "dataset"),
                    example.dataset,
                    "{}",
                    example.key
                );
                assert!(
                    !list_of(chart, "series").is_empty() || !list_of(chart, "overlays").is_empty()
                );
            }
        }
        // The bars-plus-lines example: the balance as bars, money in and
        // money out as two lines over them.
        let view = view_of(&custom(
            kassensturz_report::spec::SPEC_EXAMPLES[0].text,
            false,
        ));
        let chart = &list_of(&view, "charts")[0];
        assert_eq!(text_of(chart, "kind"), "bar");
        assert_eq!(list_of(chart, "overlays").len(), 2);
    }

    /// The answers of a yes/no field are written with the screen's words
    /// (D-525): in the categories, the legend and the table, read back the
    /// way QML reads the chart; the English words stand until it gives some.
    #[test]
    fn the_answers_of_a_yes_no_field_are_written_in_the_screens_words() {
        const BY_ANSWER: &str = r#"{
          "data": {"name": "account_balances"},
          "mark": "bar",
          "encoding": {
            "x": {"field": "owed", "type": "nominal"},
            "y": {"field": "balance", "type": "quantitative"},
            "color": {"field": "owed", "type": "nominal"}}}"#;
        let with = |yes: &str, no: &str| {
            let mut asked = custom(BY_ANSWER, false);
            if let Some(custom) = asked.custom.as_mut() {
                custom.yes = yes.into();
                custom.no = no.into();
            }
            view_of(&asked)
        };
        let german = with("ja", "nein");
        let shown = list_of(&german, "charts");
        let chart = &shown[0];
        let word = |value: &QVariant| value.value::<QString>().expect("text").to_string();
        let categories: Vec<String> = list_of(chart, "categories").iter().map(word).collect();
        assert_eq!(categories, ["nein"]);
        let series = list_of(chart, "series");
        assert_eq!(text_of(&series[0], "name"), "nein");
        let table = object_of(chart, "table");
        let rows = list_of(&table, "rows");
        let cells = elements(&rows[0]).expect("a row");
        assert_eq!(word(&cells[0]), "nein");
        // Until the screen gives words, they are the English ones.
        let english = with("", "");
        let chart = &list_of(&english, "charts")[0];
        assert_eq!(word(&list_of(chart, "categories")[0]), "no");
        // No mark is left in what the screen reads.
        let marks = ['\u{E000}', '\u{E001}'];
        assert!(!word(&cells[0]).contains(marks));
        assert!(!word(&list_of(chart, "categories")[0]).contains(marks));
        assert!(!text_of(&series[0], "name").contains(marks));
    }

    /// Parts that are not supported draw nothing until the user chose to
    /// leave them out (D-508), and the placeholder has the count.
    #[test]
    fn parts_that_are_not_supported_are_drawn_only_when_chosen() {
        let with_expression = MONTHLY.replacen(
            r#""data":"#,
            r#""transform": [{"calculate": "datum.income * 2", "as": "double"}], "data":"#,
            1,
        );
        let view = view_of(&custom(&with_expression, false));
        let error = object_of(&view, "error");
        assert_eq!(text_of(&error, "code"), "report.spec-unsupported");
        assert_eq!(text_of(&error, "count"), "1");
        let drawn = view_of(&custom(&with_expression, true));
        assert_eq!(list_of(&drawn, "charts").len(), 1);
        assert_eq!(text_of(&drawn, "title"), "Money in");
    }

    /// A description that is refused, or that can't be drawn, gives its code
    /// and the place, never a message (D-034).
    #[test]
    fn a_description_that_is_refused_gives_its_code_and_place() {
        let view = view_of(&custom("{\"data\": ", false));
        let error = object_of(&view, "error");
        assert_eq!(keys(&error), ["code", "path", "reason"]);
        assert_eq!(text_of(&error, "code"), "report.spec-invalid");
        assert_eq!(text_of(&error, "reason"), "not-json");
        let view = view_of(&custom(
            &MONTHLY.replace(
                "\"income\", \"type\": \"quantitative\"}}}",
                "\"nope\", \"type\": \"quantitative\"}}}",
            ),
            false,
        ));
        let error = object_of(&view, "error");
        assert_eq!(text_of(&error, "reason"), "unknown-field");
        assert!(
            text_of(&error, "path").contains("layer[0]"),
            "{}",
            text_of(&error, "path")
        );
        // Too many rows are refused with the code of the limit.
        let big = format!("{{\"title\": \"{}\"}}", "x".repeat(40_000));
        let view = view_of(&custom(&big, false));
        let error = object_of(&view, "error");
        assert_eq!(text_of(&error, "code"), "report.spec-too-big");
        assert_eq!(text_of(&error, "limit"), "bytes");
    }

    /// A free color of a description (`#rrggbb`) reaches QML as text in the
    /// chart's `extraColors`, and a series in it has a color index from
    /// `EXTRA_COLOR_BASE` on and no marker (M7a.10).
    #[test]
    fn free_colors_of_a_description_reach_qml_as_text() {
        let coloured = MONTHLY.replacen(
            "\"data\"",
            "\"config\": {\"range\": {\"category\": [\"#00ff7f\", \"grey\"]}}, \"data\"",
            1,
        );
        let view = view_of(&custom(&coloured, false));
        let chart = &list_of(&view, "charts")[0];
        let extra: Vec<String> = list_of(chart, "extraColors")
            .iter()
            .map(|color| color.value::<QString>().expect("text").to_string())
            .collect();
        assert_eq!(extra, ["#00FF7F"]);
        let own = list_of(chart, "series");
        assert_eq!(
            number_of(&own[0], "color"),
            i32::from(kassensturz_charts::EXTRA_COLOR_BASE)
        );
        assert_eq!(number_of(&own[0], "marker"), -1);
        // A description without free colors has an empty list, not a missing key.
        let plain = view_of(&custom(MONTHLY, false));
        assert!(list_of(&list_of(&plain, "charts")[0], "extraColors").is_empty());
    }

    /// The series of a chart over time reach the description's dataset, and
    /// an id the book does not know is counted (Q-353).
    #[test]
    fn the_series_a_user_picked_reach_a_chart_over_time() {
        let over_time = r#"{"data": {"name": "category_over_time"}, "mark": "line",
          "encoding": {"x": {"field": "month", "type": "temporal", "timeUnit": "yearmonth"},
          "y": {"field": "total", "type": "quantitative"},
          "color": {"field": "series", "type": "nominal"}}}"#;
        let book = book();
        let rent = category_id(&book, "Rent");
        let mut request = custom(over_time, false);
        request.series = vec![rent.to_string(), "not-an-id".into()];
        let view = view_object(&charts::charts(&book, &TestLocale, &request));
        assert_eq!(number_of(&view, "missing"), 1);
        let chart = &list_of(&view, "charts")[0];
        assert_eq!(text_of(chart, "dataset"), "category_over_time");
        let series = list_of(chart, "series");
        assert_eq!(series.len(), 1);
        assert_eq!(text_of(&series[0], "name"), "Rent");
    }

    #[test]
    fn hovering_the_legend_takes_no_room_above_it() {
        // The line with the point in focus sits above the legend. Shown while
        // the pointer rests on a legend entry, it pushed the entry away from
        // the pointer and the legend flickered (M6-B163, like M6-B18).
        let view = include_str!("../qml/ChartView.qml");
        let focus_line = view
            .find("// The text of the point in focus, also for those who see it.")
            .expect("the line with the point in focus");
        let legend = view.find("// The legend:").expect("the legend");
        assert!(focus_line < legend, "the line sits above the legend");
        assert!(
            view[focus_line..legend]
                .contains("visible: !view.showTable && view.current >= 0 && view.legendTip < 0"),
            "the line must hide while the pointer rests on the legend"
        );
    }
}
