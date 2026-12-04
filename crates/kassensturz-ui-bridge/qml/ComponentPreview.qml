// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// Shows one component of the properties panel with the real figures of the
// open book (M6a.7): a chart, a table, a key figure card or a progress bar.
// What to ask `BookCharts` and `BookCards` for comes from the component's
// `preview` object (properties.rs), so nothing is mapped here. Every figure
// is text from Rust (D-065).

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.ki18n
import io.github.vondor.kassensturz

ColumnLayout {
    id: preview

    // `ComponentProperties.view`.
    required property var subject
    // One of the fixed period names (`this-month`, `last-month`,
    // `last-12-months`, `this-year`, `last-year`).
    property string period: "last-12-months"
    // The filters of the component on its page (M6c.7): the text the layout
    // gives. Undefined where there is no page around it (the properties
    // panel), where only the component's own lists narrow it.
    property var scope: undefined
    // Whether a formula is also shown in words under its figure: the
    // formula as the user writes it, what a full bar stands for and what it
    // counts. The review page of the AI shows them before the user confirms
    // a formula the AI wrote (US1.17, D-650).
    property bool explainFormula: false
    // Whether a chart shows how to read it, e.g. what a candle stands for:
    // where a chart is made or changed (the Statistic Builder, Statistics
    // and Properties), not on the Overview's tiles, where the person
    // already knows their chart (US5 Phase 3).
    property bool explainChart: false
    // Whether an empty budget table offers *Set a budget*: on a dashboard,
    // which opens the page for it; a preview has nowhere to go (B-412).
    property bool canSetBudget: false

    // *Set a budget* was pressed in an empty budget table.
    signal setBudgetClicked()

    // Whether `point` (in this item) lies on a button that works while the
    // layout is arranged too (B-412, D-904; see BudgetBars.liveAt).
    function liveAt(point: point): bool {
        const bars = emptyBudgets.item;
        return bars !== null && bars.liveAt(mapToItem(bars, point));
    }

    readonly property var asked: subject?.preview ?? ({})
    readonly property var charts: chartData.view?.charts ?? []
    // The categories that more than one column counts (D-339).
    readonly property var shared: chartData.view?.shared ?? []
    // What each column adds up to, for the cards of the board (D-341).
    readonly property var totals: chartData.view?.totals ?? []
    readonly property var cardSets: cardData.view?.sets ?? []
    // A card or a progress bar that shows the result of a formula instead of a
    // key figure (M6b.7).
    readonly property bool usesFormula: (asked.shows === "card" || asked.shows === "progress")
        && asked.usesFormula === true
    readonly property var formulaView: formulaData.view ?? ({})
    readonly property var formulaResult: formulaView.result
    // Headings, notices and boxes show no figures: nothing is asked of the
    // book for them, so there is nothing that can fail (M6-B19).
    // The budget bars (M6c.5) are drawn by `BudgetBars` from `BookBudgets`,
    // and so are the figures of the budgets' table (D-666).
    readonly property bool shownAsBudgets: asked.shows === "budget-progress" || asked.shows === "budget-table"
    readonly property var budgetBars: budgetData.view?.bars ?? []
    readonly property bool textOnly: asked.shows !== undefined && !shownAsBudgets && !["chart", "table", "card", "progress"].includes(asked.shows)
    readonly property bool failed: usesFormula || textOnly ? false
        : shownAsBudgets ? budgetData.view?.error !== undefined
        : asked.shows === "card" || asked.shows === "progress"
        ? cardData.view?.error !== undefined : chartData.view?.error !== undefined
    // Whether the failure is one the chart can say in words: a custom
    // chart's description, or a column's formula (B-477), e.g. a category
    // it names was renamed. Anything else gets the general message.
    readonly property bool customError: ["report.spec-", "report.formula-"]
        .some(prefix => (chartData.view?.error?.code ?? "").startsWith(prefix))
    // What the object that drew the component says about its filters.
    readonly property var filterView: shownAsBudgets ? budgetData.view?.filter
        : usesFormula ? formulaView.filter
        : asked.shows === "card" || asked.shows === "progress" ? cardData.view?.filter : chartData.view?.filter
    // A filter that chooses nothing says so; it is not an empty period.
    readonly property bool filterNothing: filterView?.nothing ?? false
    readonly property bool nothing: !failed && !filterNothing && !usesFormula && !textOnly && !shownAsBudgets && (asked.shows === "card" || asked.shows === "progress"
        ? cardSets.length === 0 : charts.length === 0)
    // Whether `FilterNotes` has anything to say (the same test as its own
    // `quiet`), so it is only made when it has.
    readonly property bool hasFilterNotes: !hideNote && (filterView?.own ?? []).some(word => !(accountsInTitle && word === "accounts"))
        || !hideNote && (filterView?.filtered ?? []).some(word => word !== "period" && !(accountsInTitle && word === "accounts"))
        || (filterView?.notes ?? []).some(note => !(hideNote && (note.kind === "not-applied" || note.kind === "average-early" || note.kind === "average-so-far" || note.kind === "compare-early")))
    // Every tile can leave out its grey marks (US1.9, #523; M6-B202, #581,
    // D-663). A title it draws then names the accounts it counts.
    readonly property bool hideNote: (subject?.fields ?? []).some(f => f.key === "hide_note" && f.flag)
    readonly property var accountNames: filterView?.accounts ?? []
    readonly property bool accountsInTitle: hideNote && (filterView?.filtered ?? []).includes("accounts") && accountNames.length > 0
    // What to call it when the user gave it no title (the grid editor's
    // built-in components have none, D-316).
    property string fallbackTitle: ""
    readonly property string title: {
        const field = (subject?.fields ?? []).find(f => f.key === "title");
        const base = words.resolve(field && field.text !== "" ? field.text : fallbackTitle, period);
        if (!accountsInTitle) {
            return base;
        }
        const more = filterView?.accountsMore ?? 0;
        const named = more > 0
            ? i18nContext.i18nc("@info %1 is a list of names, %2 how many more there are", "%1 and %2 more", accountNames.join(", "), more)
            : accountNames.join(", ");
        return base !== "" ? i18nContext.i18nc("@title %1 is the title of a card, %2 the accounts it counts", "%1 · %2", base, named) : named;
    }

    readonly property FormulaWords formulaWords: FormulaWords {}

    // The text of one of the component's fields: a formula comes in the
    // user's number format (D-295).
    function fieldText(key: string): string {
        const found = (subject?.fields ?? []).find(field => field.key === key);
        return found?.text ?? "";
    }

    readonly property KI18nContext i18nContext: KI18nContext {
        translationDomain: "kassensturz"
    }

    KpiNames {
        id: names
    }

    TitleWords {
        id: words
    }

    BookCharts {
        id: chartData
    }

    BookCards {
        id: cardData
    }

    BookFormula {
        id: formulaData
    }

    BookBudgets {
        id: budgetData
    }

    // The card of a formula's result, in the shape the cards of the key
    // figures have, so `KpiCard` shows it like one of them (M6b.7).
    function formulaCard(result: var): var {
        return {
            measure: "formula",
            value: result.value,
            exactValue: result.exactValue,
            negative: result.negative,
            previous: "",
            change: "",
            changePercent: "",
            direction: "none"
        };
    }

    // Asks again, e.g. after the book changed.
    function refresh() {
        show();
    }

    function show() {
        // Read from `subject` itself: this runs from its change signal, before
        // the bindings that depend on it (`asked`) have been worked out again.
        const want = subject?.preview;
        const filters = scope ?? want?.scope ?? "";
        budgetData.setScope(filters);
        chartData.setScope(filters);
        cardData.setScope(filters);
        formulaData.setScope(filters);
        if ((want?.shows === "budget-progress" || want?.shows === "budget-table") && period !== "") {
            budgetData.setBudgets(want.budgets ?? "");
            budgetData.show(period, want.only);
            return;
        }
        if (want === undefined || period === "" || !["chart", "table", "card", "progress"].includes(want.shows)) {
            return;
        }
        if (want.spec !== undefined && want.spec !== "") {
            // A custom chart is drawn from its own description (M6e.3); the
            // choices of the dataset it names are the series and the
            // categories of its budgets.
            // A yes/no answer is marked in the chart's names; these are the
            // words for it in the user's language (D-525).
            chartData.setAnswerWords(preview.i18nContext.i18nc("@label the answer yes of a yes/no field, in a chart's names", "yes"),
                                     preview.i18nContext.i18nc("@label the answer no of a yes/no field, in a chart's names", "no"));
            chartData.showCustom(want.spec, want.partial === true, period, want.chosen + ";" + want.only);
        } else if (want.shows === "progress" && want.usesFormula === true) {
            formulaData.showBar(period, want.formula, want.target);
        } else if (want.shows === "card" && want.usesFormula === true) {
            formulaData.show(period, want.formula, false);
        } else if (want.shows === "card" || want.shows === "progress") {
            cardData.showDataset(subject.dataset, period, want.compare);
        } else {
            chartData.showWith(subject.dataset, want.chart, period, want.grouping, want.chosen + ";" + want.only + ";" + want.columns, want.showHidden);
        }
    }

    // The card of the measure in each currency's set.
    readonly property var shownCards: cardSets
        .map(set => set.cards.find(card => card.measure === asked.measure))
        .filter(card => card !== undefined)

    onSubjectChanged: show()
    onPeriodChanged: show()
    onScopeChanged: show()
    Component.onCompleted: show()

    spacing: Kirigami.Units.largeSpacing

    // The messages are made only when there is something to say: a message
    // that is made and hidden still costs its whole subtree every time a
    // component is made, and the Overview makes one per widget (M6-B30).
    Loader {
        Layout.fillWidth: true
        active: preview.failed && !preview.customError
        visible: active

        sourceComponent: Kirigami.InlineMessage {
            visible: true
            type: Kirigami.MessageType.Warning
            text: preview.i18nContext.i18nc("@info", "This couldn't be shown right now. Try another period, or open the page again.")
        }
    }

    // A custom chart that can't be drawn says why in the words of its
    // description (M6e.3, D-508): parts that are not supported, a text that
    // is too big or can't be read.
    // A column whose formula can't be worked out says why the same way
    // (B-477), as a number card with a formula does.
    Loader {
        Layout.fillWidth: true
        active: preview.failed && preview.customError
        visible: active

        sourceComponent: FormError {
            result: chartData.view?.error ?? ({})
            // Nothing from the description's text may look like markup.
            visible: result.code !== undefined
        }
    }

    // A category that is in more than one column counts in each of them
    // (D-339): said plainly, never refused.
    Loader {
        Layout.fillWidth: true
        active: preview.shared.length > 0
        visible: active

        sourceComponent: Kirigami.InlineMessage {
            visible: true
            type: Kirigami.MessageType.Information
            text: preview.shared.length === 0 ? "" : preview.i18nContext.i18nc("@info %1 is the name of a category, %2 the names of the columns it is in", "“%1” is in more than one column (%2), so it is counted in each of them. Added together, the columns count it twice.", preview.shared[0].category, preview.shared[0].columns.join(", "))
        }
    }

    // The marks and notes about the filters, under the figures' own notes
    // (D-350). Nothing is drawn when the component is not filtered.
    Loader {
        Layout.fillWidth: true
        active: preview.hasFilterNotes
        visible: active

        sourceComponent: FilterNotes {
            filter: preview.filterView
            accountsInTitle: preview.accountsInTitle
            hideMarks: preview.hideNote
        }
    }

    Loader {
        Layout.fillWidth: true
        active: preview.nothing
        visible: active

        sourceComponent: Kirigami.PlaceholderMessage {
            text: preview.i18nContext.i18nc("@info", "There is nothing to show for this period yet. Add transactions, or choose another period.")
        }
    }

    // The transactions list (US4.7, D-716), as the Overview's tile lists
    // it, so the Statistic Builder can show it before it is kept (US5.5,
    // #753). The rows, their order and every amount come from
    // `BookTransactions`; nothing opens from here.
    Loader {
        Layout.fillWidth: true
        active: preview.asked.shows === "transactions" && preview.period !== ""
        visible: active

        sourceComponent: ColumnLayout {
            id: listed

            readonly property string rows: (preview.subject?.fields ?? []).find(field => field.key === "rows")?.word ?? ""
            readonly property string scope: preview.scope ?? preview.asked.scope ?? ""
            readonly property var shown: listedFeed.view?.rows ?? []
            readonly property int total: listedFeed.view?.total ?? 0
            readonly property bool failed: listedFeed.view?.error !== undefined
            readonly property bool narrowed: (listedFeed.view?.filter?.filtered ?? []).indexOf("categories") >= 0
            readonly property bool tagged: (listedFeed.view?.filter?.filtered ?? []).indexOf("tags") >= 0

            function ask() {
                listedFeed.setScope(scope);
                listedFeed.show(preview.period, rows);
            }

            onRowsChanged: ask()
            onScopeChanged: ask()
            Component.onCompleted: ask()

            Connections {
                target: preview

                function onPeriodChanged() {
                    listed.ask();
                }
            }

            spacing: 0

            BookTransactions {
                id: listedFeed
            }

            Controls.Label {
                Layout.fillWidth: true
                visible: !listed.failed && listed.total === 0 && listedFeed.view !== undefined
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Kirigami.Theme.disabledTextColor
                text: listed.tagged && listed.narrowed
                    ? preview.i18nContext.i18nc("@info", "No transactions with these tags in these categories in this period.")
                    : listed.tagged
                    ? preview.i18nContext.i18nc("@info", "No transactions with these tags in this period.")
                    : listed.narrowed
                    ? preview.i18nContext.i18nc("@info", "No transactions in these categories in this period.")
                    : preview.i18nContext.i18nc("@info", "No transactions in this period.")
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                visible: listed.failed
                type: Kirigami.MessageType.Warning
                text: preview.i18nContext.i18nc("@info", "This couldn't be shown right now. Try another period, or open the page again.")
            }

            Repeater {
                model: listed.shown

                delegate: TransactionRow {
                    required property var modelData

                    Layout.fillWidth: true
                    date: modelData.date
                    otherParty: modelData.otherParty
                    category: modelData.other
                    amount: modelData.amount
                    exactAmount: modelData.exact
                    incoming: modelData.incoming
                    kind: modelData.kind
                    account: listedFeed.view?.severalAccounts ? modelData.account : ""
                }
            }

            Controls.Label {
                Layout.fillWidth: true
                Layout.topMargin: Kirigami.Units.smallSpacing
                visible: listed.total > listed.shown.length
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font: Kirigami.Theme.smallFont
                color: Kirigami.Theme.disabledTextColor
                text: preview.i18nContext.i18nc("@info %1 is how many are listed, %2 how many there are", "Showing the newest %1 of %2.", listed.shown.length, listed.total)
            }

            FilterNotes {
                Layout.fillWidth: true
                filter: listedFeed.view?.filter
                hideMarks: preview.hideNote
            }
        }
    }

    // The money-flow chart (US7, #821) has a picture of its own.
    Repeater {
        model: preview.asked.shows === "chart" ? Array.from(preview.charts).filter(c => c.kind === "flow") : []

        FlowChart {
            required property var modelData

            Layout.fillWidth: true
            chart: modelData
            title: (chartData.view?.title ?? "") !== "" ? chartData.view.title : preview.title
            period: preview.period
            scope: preview.scope ?? preview.asked.scope ?? ""
        }
    }

    Repeater {
        model: preview.asked.shows === "chart" ? Array.from(preview.charts).filter(c => c.kind !== "flow") : []

        ChartView {
            required property var modelData

            Layout.fillWidth: true
            chart: modelData
            // Which way bars go (D-679); charts without the setting are
            // automatic.
            orientation: (preview.subject?.fields ?? []).find(f => f.key === "orientation")?.word ?? "auto"
            // Which candles have a filled box (D-748).
            candleFill: (preview.subject?.fields ?? []).find(f => f.key === "candle_fill")?.word ?? "up-hollow"
            // Which changes of a comparison stay uncoloured (D-760).
            neutral: (preview.subject?.fields ?? []).find(f => f.key === "neutral")?.word ?? "off"
            // *Show the legend*; a chart without the setting shows it.
            showLegend: (preview.subject?.fields ?? []).find(f => f.key === "legend")?.flag ?? true
            explain: preview.explainChart
            // A custom chart's description may carry a title of its own.
            title: (chartData.view?.title ?? "") !== "" ? chartData.view.title : preview.title
        }
    }

    Repeater {
        model: preview.asked.shows === "table" ? Array.from(preview.charts).filter(c => c.kind !== "flow") : []

        ColumnLayout {
            id: tableBox

            required property var modelData

            Layout.fillWidth: true

            Kirigami.Heading {
                Layout.fillWidth: true
                level: 3
                text: preview.title
                visible: text.length > 0
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
            }

            ChartTable {
                Layout.fillWidth: true
                chart: tableBox.modelData
                neutral: (preview.subject?.fields ?? []).find(f => f.key === "neutral")?.word ?? "off"
            }

            // A table of averages ends with the average of all of it, divided
            // from the exact total (D-648).
            Controls.Label {
                Layout.fillWidth: true
                visible: (tableBox.modelData.per ?? "") !== ""
                font.bold: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: tableBox.modelData.per === "per-quarter"
                    ? preview.i18nContext.i18nc("@label %1 is an amount of money", "Spent per quarter on average: %1", tableBox.modelData.total)
                    : tableBox.modelData.per === "per-year"
                    ? preview.i18nContext.i18nc("@label %1 is an amount of money", "Spent per year on average: %1", tableBox.modelData.total)
                    : preview.i18nContext.i18nc("@label %1 is an amount of money", "Spent per month on average: %1", tableBox.modelData.total)
            }
        }
    }

    Kirigami.Heading {
        Layout.fillWidth: true
        level: 3
        text: preview.title
        visible: text.length > 0 && preview.shownAsBudgets
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
    }

    // A table without a budget to list says why with the bars' own words.
    Loader {
        id: emptyBudgets

        Layout.fillWidth: true
        active: preview.asked.shows === "budget-progress" || preview.asked.shows === "budget-table" && preview.budgetBars.length === 0
        visible: active

        sourceComponent: BudgetBars {
            shown: budgetData.view?.bars ?? []
            budgetCount: budgetData.view?.count ?? 0
            offersSet: preview.canSetBudget
            onSetBudgetClicked: preview.setBudgetClicked()
        }
    }

    // The budgets' figures as a table (D-666): each budget's period as the
    // bars show it, every cell text from Rust (D-065).
    Loader {
        Layout.fillWidth: true
        active: preview.asked.shows === "budget-table" && preview.budgetBars.length > 0
        visible: active

        sourceComponent: DataTable {
            title: preview.title
            columns: ["budget", "period", "planned", "carried_in", "available", "spent", "left", "used"]
            rows: preview.budgetBars.map(bar => [
                bar.name,
                preview.i18nContext.i18nc("@info %1 and %2 are dates", "%1 to %2", bar.firstDay, bar.lastDay),
                bar.planned,
                bar.carriedIn,
                bar.available,
                bar.spent,
                bar.left,
                bar.used
            ])
            columnNames: ({
                "budget": preview.i18nContext.i18nc("@title:column a table of budgets: what the budget is for", "Budget"),
                "period": preview.i18nContext.i18nc("@title:column a table of budgets: the days of the budget's period", "Period"),
                "planned": preview.i18nContext.i18nc("@title:column a table of budgets", "Planned"),
                "carried_in": preview.i18nContext.i18nc("@title:column a table of budgets: what came over from the period before", "Carried over"),
                "available": preview.i18nContext.i18nc("@title:column a table of budgets: planned plus carried over", "Available"),
                "spent": preview.i18nContext.i18nc("@title:column a table of budgets", "Spent"),
                "left": preview.i18nContext.i18nc("@title:column a table of budgets: available less spent", "Left"),
                "used": preview.i18nContext.i18nc("@title:column a table of budgets: the share of what is available that was spent", "Used")
            })
        }
    }

    Kirigami.Heading {
        Layout.fillWidth: true
        level: 3
        text: preview.title
        visible: text.length > 0 && (preview.asked.shows === "card" || preview.asked.shows === "progress")
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
    }

    Loader {
        Layout.fillWidth: true
        active: preview.usesFormula && preview.formulaView.empty === true
        visible: active

        sourceComponent: Kirigami.PlaceholderMessage {
            text: preview.i18nContext.i18nc("@info", "Write a formula in the properties to see its figure here.")
        }
    }

    // The mistake of a formula takes the place of its figure, in words.
    Loader {
        Layout.fillWidth: true
        active: preview.usesFormula && (preview.formulaView.mistake !== undefined || preview.formulaView.error !== undefined)
        visible: active

        sourceComponent: FormError {
            result: preview.formulaView.mistake !== undefined ? preview.formulaView.mistake.error : preview.formulaView.error
        }
    }

    Repeater {
        model: preview.asked.shows === "card" && preview.usesFormula && preview.formulaResult !== undefined
            ? [preview.formulaCard(preview.formulaResult)] : []

        KpiCard {
            Layout.fillWidth: true
        }
    }

    Repeater {
        model: preview.asked.shows === "progress" && preview.usesFormula && preview.formulaResult !== undefined
            ? [preview.formulaResult] : []

        ProgressMeter {
            required property var modelData

            Layout.fillWidth: true
            title: ""
            // "312,40 € of 400,00 €" when the bar has a target.
            valueText: (modelData.target ?? "") !== ""
                ? preview.i18nContext.i18nc("@info %1 is the figure a progress bar shows, %2 what a full bar stands for", "%1 of %2", modelData.value, modelData.target)
                : modelData.value
            permille: modelData.permille ?? 0
            // Only a percent, or a figure with a target, fills the bar; any
            // other figure is shown alone.
            hasValue: modelData.permille !== undefined
        }
    }

    // The formula in words (`explainFormula`). Every word of it comes from
    // the book and from Rust; nothing is the AI's but the formula itself.
    ColumnLayout {
        Layout.fillWidth: true
        visible: preview.explainFormula && preview.usesFormula && preview.fieldText("formula") !== ""
        spacing: 0

        Controls.Label {
            Layout.fillWidth: true
            text: preview.i18nContext.i18nc("@info %1 is a formula such as =Groceries - Restaurants", "Formula: %1", preview.fieldText("formula"))
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
        }

        Controls.Label {
            Layout.fillWidth: true
            visible: preview.asked.shows === "progress" && preview.fieldText("target") !== ""
            text: preview.i18nContext.i18nc("@info %1 is a number or a formula: what a full progress bar stands for", "A full bar is: %1", preview.fieldText("target"))
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
        }

        Controls.Label {
            Layout.fillWidth: true
            visible: (preview.formulaResult?.counted ?? []).length > 0
            text: visible ? preview.i18nContext.i18nc("@info %1 is a list of categories and groups", "Counts %1", preview.formulaWords.counts(preview.formulaResult.counted)) : ""
            font: Kirigami.Theme.smallFont
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
        }
    }

    Repeater {
        model: preview.asked.shows === "card" && !preview.usesFormula ? preview.shownCards : []

        KpiCard {
            Layout.fillWidth: true
        }
    }

    Repeater {
        model: preview.asked.shows === "progress" && !preview.usesFormula ? preview.shownCards : []

        ProgressMeter {
            required property var modelData

            Layout.fillWidth: true
            title: names.measure("savings-rate")
            hasValue: modelData.value !== ""
            valueText: modelData.value !== "" ? modelData.value : names.noValue()
            permille: modelData.permille ?? 0
        }
    }
}
