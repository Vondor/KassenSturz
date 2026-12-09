# Complete export format

The complete export holds a whole KassenSturz book in one JSON file (D-029, D-100). It is the stable way to move a book's data: into a new book, to another program, or from a development build of the Alpha to the Beta (D-045, D-046, D-536). Unlike the book file itself (`docs/BOOK_FORMAT.md`), this format is meant to be read and written by other programs, so it changes only with a new [version](#versions).

**Status: version 17** (D-1025). Versions 1 to 16 are read as [described below](#versions).

In the command-line tool, `export FILE --format book` writes it and `create --from FILE` makes a new book from it. In code, `BookExport` (ID `book`) in `kassensturz-export` writes it, `read_book` reads it, and `export_book` and `fill_book` in `kassensturz-pipeline` connect it to a book.

## What is in it

Everything the book holds, with its IDs: the settings, the currencies with their decimal places, the banks, the accounts and categories, the payees, the tags, the saved views and dashboards, the category groups and the hidden categories, the budgets with their dated amounts, the planned payments with what was decided about their payments, the remembered monthly moves between the user's own accounts, the price table, the Rules, the transactions with all their parts, what a bank or file delivered for a part, the amount a part had in a withdrawn currency before it was converted, the date and payee a part's account shows if they aren't its transaction's, the notes, numbers, status and tags of parts, the links to a transaction's documents, and which parts a Rule booked.

Left out is the **change history** (D-032, D-066). It belongs to the book file, not to its data, so a book made from the file starts with an empty history, as a new book does. How long it keeps its history is a setting and does come along.

## The file

- One JSON object (RFC 8259), encoded as UTF-8 without a byte order mark. The extension is `.json`.
- KassenSturz writes the keys in the order this document shows them, two spaces per level, and puts an object or list on one line when nothing inside it is a non-empty object or list. The file ends with a line break. The same book always gives the same file, byte for byte. Other programs don't have to write it like this: any valid JSON with the right keys reads.
- A file is at most 512 MiB (`MAX_FILE_BYTES`); a larger one is refused before it is read.

## Conventions

- **IDs** are UUIDs in their usual form with hyphens, e.g. `019a0000-0000-7000-8000-000000000001`. KassenSturz writes small letters and reads either. Every ID is unique within its kind (banks, accounts, payees, tags, rates, Rules, transactions, parts) across the whole file.
- **Dates** are ISO 8601 calendar dates, exactly `YYYY-MM-DD`, without time or time zone (D-061).
- **Currencies** are ISO 4217 codes, three capital letters, e.g. `EUR`.
- **Amounts** are JSON strings, never JSON numbers, so no program reads them as floating point (AGENTS.md §3.1 rule 1): an optional `-`, digits, and optionally a `.` and at most as many digits as the currency has decimal places in the file's [`currencies`](#currencies). KassenSturz writes exactly that many, e.g. `"-12.50"` for EUR and `"1500"` for JPY, and reads fewer, e.g. `"-12.5"`. A `+`, an exponent, spaces or digit grouping are refused. Positive amounts flow into an account, negative ones out of it.
- **Exchange rates** are JSON strings of digits with an optional `.` and more digits, e.g. `"1.0850"`, kept with all their decimal places (D-051).
- **Words** such as an account's kind are fixed English words from the lists below. They are keys, not text for users, and the same in every language.
- **Text** (names, payees, delivered text) is kept exactly as it is, including line breaks and leading or trailing spaces.
- **Empty values:** a key whose value can be empty is written with `null`. When reading, leaving such a key out means the same as `null`. A key that this document doesn't list is refused, so a mistyped key never loses data silently.

## Versions

`version` is a whole number. KassenSturz reads every version up to its own and refuses a file from a newer one (`export.newer-version`), since it can't know what that file holds. Any change to what a file can hold, even a new key, gets a new version, which this document describes, together with how an older version is read.

| Version | What changed |
|---|---|
| 1 | The first version (M2.8, D-100). |
| 2 | A part can have an `original` amount, from before it was converted out of a withdrawn currency, and a rate's `source` can be `changeover` (M2.9b, D-104). |
| 3 | A part can have a `date` and a `payee` of its own, which its account shows instead of the transaction's, as the second side of a joined Transfer does (#44, D-108). |
| 4 | The file lists the `institutions` (banks), `payees` and `tags`. An account has a `number`, `notes` and an `institution`, and may sit inside another account (`parent`); a transaction has a `note`, the date it was `entered` and `attachments` (links); a part has a `note`, a `number`, a `status` and `tags`. What the KMyMoney import used to drop (D-132). |
| 5 | The file lists the `bank_links`: which bank account an account is filled from and the day it was last fetched, without any login data (M4.4a, D-148). |
| 6 | The file lists the `views`: the saved views and dashboards, each with its ID and its document as JSON text (M6a.L, D-278). |
| 7 | The file lists the `groups` (the user's category groups, with their members) and the `hidden_categories` (M6b.L, D-290). |
| 8 | The file lists the `budgets`, each with its dated amounts (M6c.L, D-344, D-345). |
| 9 | A budget lists its `categories` (one or more) and the `accounts` it counts from, in place of its one `category` (US1.10, D-639, D-640). |
| 10 | A monthly budget has a `salary_day`: the day of the month its periods start on, for a budget that repeats every salary month (D-651). |
| 11 | A budget has a `name`: the name the user gave it, or `null` (M6-B203, D-664). |
| 12 | A budget lists what it `counts`, from which day on: dated sets of `categories` and `accounts`, in place of its one `categories` and `accounts` (US3.2, D-689, D-690). |
| 13 | A transaction has `tags` on the whole of it, besides each part's own (US4.8, D-712). |
| 14 | The file lists the `schedules`: the planned payments, each with the occurrences that were matched to an entry or skipped (US7, D-769). |
| 15 | The file lists the `recurring_moves`: the monthly moves between the user's own accounts that the user asked to be joined by themselves (US7, B-263, D-749). Before, a book moved through the complete export lost them. |
| 16 | A Rule has `tags` it adds; a transaction says which of its tags a Rule added (`tags_by_rule`) and which tags the user took off it by hand (`tags_taken_off`), so the Rules never put those back (D-827, D-828). |
| 17 | A transaction says whether the user `locked` it, so no Rule and no change the AI prepares touches it (D-1018, D-1025). Before, a book moved through the complete export lost every lock (B-490). |

An older file is read as version 17 without what came later: a version 16 file has no locked transactions, and a version 16 transaction with `locked` is refused; a version 15 file has no tags on Rules and every tag on a transaction counts as the user's, and a version 15 Rule with `tags`, or a version 15 transaction with `tags_by_rule` or `tags_taken_off`, is refused; a version 14 file has no remembered monthly moves, and a version 14 file with `recurring_moves` is refused; a version 13 file has no planned payments, and a version 13 file with `schedules` is refused; a version 12 transaction has no tags on the whole, and a version 12 transaction with `tags` is refused; a version 11 budget's `categories` and `accounts` are read as one set from its `first_day`, and a version 11 budget with `counts`, or a version 12 budget with `categories` or `accounts`, is refused; a version 10 budget has no name, and a version 10 budget with `name` is refused; a version 9 budget's months are calendar months, and a version 9 budget with `salary_day` is refused; a version 8 budget's `category` is read as a list of that one category with no accounts, and a version 8 budget with `categories` or `accounts` is refused; a version 1 file with a part's `original` key or a rate from `changeover` in it is refused, so is a version 1 or 2 file with a part's `date` or `payee` key, so is a version 1 to 3 file with any key of version 4, and so is a version 1 to 4 file with `bank_links`, and so is a version 1 to 5 file with `views`, and so is a version 1 to 6 file with `groups` or `hidden_categories`, and so is a version 1 to 7 file with `budgets` (`export.unknown-value`, `export.bad-value`). A version 4 file must have all three lists of version 4, a version 5 file the `bank_links` list too, a version 6 file the `views` list too, a version 7 file the `groups` and `hidden_categories` lists too, and a version 8 file the `budgets` list too, a version 14 file the `schedules` list too, and a version 15 file the `recurring_moves` list too, even when they are empty (`export.missing-value`).

## The top level

```json
{
  "format": "kassensturz-book",
  "version": 1,
  "settings": {...},
  "currencies": [...],
  "institutions": [...],
  "accounts": [...],
  "bank_links": [...],
  "views": [...],
  "groups": [...],
  "hidden_categories": [...],
  "budgets": [...],
  "schedules": [...],
  "recurring_moves": [...],
  "payees": [...],
  "tags": [...],
  "rates": [...],
  "rules": [...],
  "transactions": [...]
}
```

| Key | Value |
|---|---|
| `format` | Always `"kassensturz-book"`. A JSON file without it isn't a complete export (`export.not-a-book`). |
| `version` | The [version](#versions) of the format: `17`. |
| `settings` | The book's [settings](#settings). |
| `currencies` | The [currencies](#currencies) the book uses. |
| `institutions` | The [banks](#banks) the accounts are held at. Version 4 and later. |
| `accounts` | The [accounts and categories](#accounts-and-categories). |
| `bank_links` | The [bank links](#bank-links): which bank account an account is filled from. Version 5 and later. |
| `views` | The [saved views and dashboards](#views-and-dashboards). Version 6 and later. |
| `groups` | The [category groups](#category-groups-and-hidden-categories). Version 7 and later. |
| `hidden_categories` | The IDs of the [categories hidden from charts](#category-groups-and-hidden-categories). Version 7 and later. |
| `budgets` | The [budgets](#budgets). Version 8 and later. |
| `schedules` | The [planned payments](#planned-payments). Version 14 and later. |
| `recurring_moves` | The [remembered monthly moves](#remembered-monthly-moves). Version 15 and later. |
| `payees` | The [payees](#payees) with their details. Version 4 and later. |
| `tags` | The [tags](#tags) transactions and parts can carry. Version 4 and later. |
| `rates` | The [price table](#rates). |
| `rules` | The [Rules](#rules), as a tree. |
| `transactions` | The [transactions](#transactions) with their parts. |

All of them are required.

### Settings

| Key | Value |
|---|---|
| `rounding_mode` | How the book's calculations round (D-027): `half_away_from_zero`, `half_even`, `half_toward_zero`, `toward_zero`, `away_from_zero`, `floor` or `ceiling`. |
| `history_keep_days` | For how many days the book keeps its change history (D-066), a whole number from 0; `null` for forever. |

### Currencies

One object per currency the book uses, sorted by code. Every amount in the file is in one of them.

| Key | Value |
|---|---|
| `code` | The ISO 4217 code. |
| `minor_digits` | How many decimal places the book stores for it (D-027), 0 to 18. The amounts in the file are written with these, and a new book made from the file keeps them, even if KassenSturz's own currency table says otherwise. |

### Banks

One object per bank (institution) an account is held at, sorted by name. Version 4 and later.

| Key | Value |
|---|---|
| `id` | Its ID. |
| `name` | Its name. |
| `bank_code` | Its bank code, sort code or BIC as the user or the imported file gave it, or `null`. |
| `contact` | The user's contact there, or `null`. |
| `address` | Its address as text, lines separated by line breaks, or `null`. |
| `phone` | Its phone number, or `null`. |

### Accounts and categories

One object per account and category, including the internal account for starting balances. KassenSturz writes the accounts sorted by name, then the internal account, then the categories as a tree, each after the one it sits inside. A file may list them in any order.

| Key | Value |
|---|---|
| `id` | Its ID. |
| `name` | Its name. Names are unique, ignoring capitals: among the accounts, and among the categories inside the same category. |
| `kind` | `asset` or `liability` for an account, `income` or `expense` for a category, `equity` for the internal account for starting balances. |
| `currency` | Its currency. |
| `type` | For an account: `checking`, `savings`, `cash` or `credit_card`. `null` for the others. |
| `closed` | `true` if the user closed it. Only an account whose balance is zero can be closed. |
| `parent` | For a category inside another one: that category's ID. From version 4 also for an account grouped under another account of the same kind, as an imported KMyMoney file may group them: that account's ID. Otherwise `null`. |
| `number` | For an account: its number or IBAN at the bank, or `null`. Always `null` for a category and the internal account. Version 4 and later. |
| `notes` | What the user noted about it, or `null`. Version 4 and later. |
| `institution` | For an account: the ID of the [bank](#banks) it is held at, or `null`. Always `null` for a category and the internal account. Version 4 and later. |

### Bank links

One object per account that is filled from a bank account (D-148), sorted by account ID. Version 5 and later. A link names the bank account so that it is found again in any bank login that lists it, on this computer or another: it holds no login name, PIN or anything else from a login (D-139).

| Key | Value |
|---|---|
| `account` | The ID of the [account](#accounts-and-categories) in the book: an `asset` or `liability` account. One link per account. |
| `iban` | The bank account's IBAN, without spaces and in capitals, or `null` if it has none, as a credit card usually hasn't. |
| `bank_code` | The bank's code in its country, e.g. a German bank code, or `null`. Required with `number` when `iban` is `null`. |
| `number` | The number the bank lists the account by, e.g. a card number as the bank shows it, or `null`. Required with `bank_code` when `iban` is `null`. |
| `last_fetched` | The day the account was last fetched from the bank, as a date, or `null` before the first fetch. |

### Views and dashboards

One object per saved view or dashboard (D-278), dashboards first, each kind in the order of its list in the book. Version 6 and later.

| Key | Value |
|---|---|
| `id` | The document's ID. Unique. |
| `document` | The document as **JSON text** (a string, not a nested object), exactly as the book keeps it, so a round trip changes nothing. It says its own `kind` (`view` or `dashboard`), `name` and `version`; the book relies on those three keys, on `format` being `kassensturz-dashboard` and on a size of at most 1 MiB when it is filled (`store.view-document-invalid`, `store.view-document-too-big`, `store.view-name-taken`). Everything else in it is checked when it is used, by the reporting layer (D-281). |

### Category groups and hidden categories

`groups` has one object per category group ("My groups", D-290), in the order of their list in the book. Version 7 and later. Groups and hidden categories never change a category, a transaction or a total; they are ways of looking at the figures, which the reports read (D-291).

| Key | Value |
|---|---|
| `id` | The group's ID. Unique. |
| `name` | Its name: 1 to 200 characters, no spaces around it, unique among the groups ignoring capitals (`store.group-name-taken`). In a file it may be a category's name too, as it may become in a book once a category gets that name. |
| `kind` | `expense` or `income`: every member is a category or group of this kind (`store.group-wrong-kind`). |
| `members` | Its members in their order, each an object with exactly one key: `category` with a category's ID, or `group` with another group's ID, which may come later in the list. A member is in a group once (`export.duplicate`). |

The book checks when it is filled that every member is in the file and of the group's kind (`store.unknown-account`, `store.not-a-category`, `store.unknown-group`), that no group ends up inside itself (`store.group-loop`), that groups go at most four levels deep (`store.group-too-deep`), and that there are at most 200 groups with at most 500 members each (`store.too-many-groups`, `store.too-many-group-members`).

`hidden_categories` lists the IDs of the categories the user hid from charts, each once (`export.duplicate`); each must be a category in the file (`store.unknown-account`, `store.not-a-category`). A hidden category stays in its groups (Q-225).

### Budgets

`budgets` has one object per budget (D-344, D-345), in the order the book lists them (the order they were made). Version 8 and later. A budget is an amount the user plans to spend on one or more spending categories in each of its periods, optionally only what was paid from some of the user's accounts (D-639); it never changes a booking, a balance or a total, which the reports read (D-346, D-347).

| Key | Value |
|---|---|
| `id` | The budget's ID. Unique. |
| `name` | The name the user gave it, e.g. `"Holiday"`, or `null` (or left out) for none, which the app calls by its categories. Spaces around it are left out and an empty name is none; at most 100 characters on one line (`store.budget-name`). Names may repeat. Version 11 and later (D-664). |
| `counts` | What it counts, oldest first, each a set as below: the categories and accounts it counts from that set's `from_day` until the next set's, so earlier periods keep what they counted (D-689). The first starts on `first_day`; each later one on the first day of one of its periods, not after `last_day`, each day once (`store.budget-period`: `counts-before-start`, `not-period-start`, `counts-twice`, `amount-after-end`). At most 1,200 (`store.budget-too-many`, `counts`). Every set is in the budget's one currency (`store.budget-choice`, `currencies`). Two budgets share no category on overlapping days of their sets, or share none of the accounts they count from (`store.budget-overlap`). Version 12 and later; versions 9 to 11 have the one set's `categories` and `accounts` on the budget itself, and a version 8 file `category`, the ID of its one category. |
| `every` | How long one period is: `month`, `quarter` or `year` (calendar months, quarters or years; it repeats) or `range` (one stretch of days; it doesn't repeat). |
| `salary_day` | For `month`, the day of the month each period starts on, 2 to 31: a salary month, from that day to the day before it in the next month, in a shorter month its last day (D-645, D-651). `null` or left out for calendar months and for every other `every` (`export.bad-value`). Version 10 and later. |
| `first_day` | The first day of its first period: for `month`, `quarter` and `year` the first day of one (for a salary month, a salary day). |
| `last_day` | The last day of its last period, or `null` if it keeps going (never for `range`): for `month`, `quarter` and `year` the last day of one. A `range` touches at most 1,200 calendar months (`store.budget-period`). |
| `amounts` | What it plans, oldest first, each an object as below. The first starts on `first_day`; each later one on the first day of one of its periods, and applies until the next (`store.budget-period`: `first-amount-missing`, `amount-twice`, `not-period-start`, `amount-before-start`, `amount-after-end`). At most 1,200 (`store.budget-too-many`). |

Each set:

| Key | Value |
|---|---|
| `from_day` | The first day of the period from which it counts. |
| `categories` | The IDs of its spending categories, at least one and at most 100, each once, all in one currency, in the order the user chose them; each must be in the file (`store.unknown-account`, `store.budget-not-spending`, `store.budget-choice`, `store.budget-too-many`). |
| `accounts` | The IDs of the user's own accounts it counts from, at most 100, each once, each in the file; empty for every account (`store.unknown-account`, `store.budget-choice`, `store.budget-too-many`). |

Each amount:

| Key | Value |
|---|---|
| `from_day` | The first day of the period from which it applies. |
| `amount` | The [amount](#conventions) planned for each period, above zero (`store.budget-amount`). |
| `currency` | Its currency: the categories' currency (`store.budget-amount`, `currency`). |
| `carry_over` | `true` or `false`: whether what is left at the end of each period, or what was spent beyond the amount, goes into the next one (Q-266). Always `false` for `range` (`store.budget-period`, `carry-over-on-range`). |

### Planned payments

`schedules` has one object per planned payment (D-769, `docs/SCHEDULES.md`), in the order the book lists them (the order they were made). Version 14 and later. A planned payment is a payment the user expects on a day, repeating; it is only a plan, which moves no money. Its payments (occurrences) are worked out from the pattern, never stored; the file keeps only those that were decided.

| Key | Value |
|---|---|
| `id` | The plan's ID. Unique. |
| `name` | What it is for: 1 to 60 characters on one line, without spaces around it (`store.schedule-invalid`, `name`). |
| `account` | The ID of the user's account it is paid from or into, in the amount's currency (`store.not-an-account`, `store.schedule-currency-differs`). |
| `amount` | The amount, never zero: negative for money out, as text with the currency's decimal places. |
| `currency` | The amount's currency, a listed one. |
| `tolerance` | How much a matching entry may differ, in the same currency: `"0.00"` or more, less than the amount (`store.schedule-invalid`, `tolerance-range`). |
| `category` | The ID of the category to give a matching entry that has none, a category in the amount's currency (`store.schedule-category`), or `null`. |
| `party_iban`, `party_name` | The other party's IBAN and name as the bank shows them, at most 140 characters each, or `null`. When one is given, only an entry naming the same one matches (IBAN first; spaces and capitals ignored). |
| `unit`, `every` | How it repeats: every `every` (1 to 52) `week`s, `month`s or `year`s (`every-range`). |
| `anchor` | The first due date, the one the pattern is counted from. |
| `track_from` | The first date a payment counts, never before `anchor` (`end-before-start`). |
| `ends_on` | The last date a payment may have, never before `anchor`, or `null` if it keeps going. |
| `paused` | `true` if the user paused it: it is not expected, matched or counted. |
| `occurrences` | The payments that were decided, each an object as below, each date once. |

Each occurrence:

| Key | Value |
|---|---|
| `due_on` | The date the pattern counts for it, before it is moved off a weekend (a payment counted for Sunday 1 November is due Monday 2 November, and kept as `2026-11-01`). |
| `status` | `matched` (an entry paid it) or `skipped` (the user skipped it this time). |
| `transaction` | For `matched`, the ID of the entry, a transaction in the file that no other occurrence names (`store.schedule-entry-taken`); for `skipped`, `null`. |

A plan is checked as the app checks a new one; an account that the file closes is still open while its plans are filled in.

### Remembered monthly moves

`recurring_moves` has one object per monthly move between two of the user's own accounts that the user asked to be joined by itself (D-749, `docs/RECURRING_MOVES.md`), in the order of their IDs. Version 15 and later. A remembered move creates nothing: it only lets the app recognise the two sides a statement brings and join them into one Transfer.

| Key | Value |
|---|---|
| `id` | The move's ID. Unique. |
| `from_account`, `to_account` | The IDs of the user's accounts the money leaves and arrives at: two different accounts, never categories (`store.not-an-account`, `store.recurring-move-invalid`). |
| `amount` | The exact amount that leaves, more than zero, as text with the currency's decimal places. |
| `currency` | The amount's currency, a listed one, which both accounts have (`store.recurring-move-invalid`, `other-currency`). |
| `day_of_month` | The day of the month the paying side was booked on, 1 to 31. |
| `from_party_iban`, `from_party_name` | The other party the paying side named, as delivered, or `null`. |
| `created_on` | The day the user remembered it. |

A move with the same accounts, amount and other party may appear only once (`store.recurring-move-exists`). A move is checked as the app checks a new one.

### Payees

One object per payee the book keeps details for, sorted by name. A transaction's `payee` is text and needs no object here; the objects hold what the user or an imported file knows about a payee beyond the name. Version 4 and later.

| Key | Value |
|---|---|
| `id` | Its ID. |
| `name` | Its name. Names are unique, ignoring capitals. |
| `address` | Its address as text, lines separated by line breaks, or `null`. |
| `email` | Its e-mail address, or `null`. |
| `phone` | Its phone number, or `null`. |
| `reference` | The user's customer or contract number there, or `null`. |
| `recognition` | How imported transactions are recognized as this payee's: `never`, `name` (the delivered name is this name) or `key_words` (the delivered text contains one of the `key_words`). |
| `key_words` | The key words for `key_words`, a non-empty list of text; `null` for the other two. |
| `ignore_case` | `true` if recognition ignores capitals. |

### Tags

One object per tag, sorted by name. Version 4 and later.

| Key | Value |
|---|---|
| `id` | Its ID. |
| `name` | Its name: 1 to 60 characters on one line, without spaces around it. Names are unique, ignoring capitals (`store.tag-name`, `store.duplicate-tag-name`). A book has at most 1,000 tags (`store.tag-too-many`, `book`, D-712). |

### Rates

The price table (D-028): one object per exchange rate, sorted by its two currencies and its date.

| Key | Value |
|---|---|
| `id` | Its ID. |
| `date` | The day it applies to. |
| `from`, `to` | The two currencies: one unit of `from` is worth `rate` units of `to`. |
| `rate` | The exchange rate. |
| `source` | Where it comes from: `manual`, entered by the user (D-028), or, only for the rate of a part's `original` amount, `changeover`, the fixed rate a withdrawn currency was replaced at (D-104). A book's price table holds no `changeover` rate (`store.changeover-rate`). |

### Rules

The auto-categorization Rules (D-014, D-088) as a tree, in the order they are tried.

| Key | Value |
|---|---|
| `id` | Its ID. |
| `name` | Its name. |
| `match` | `all` if every condition must match, `any` if one is enough. |
| `conditions` | Its [conditions](#conditions). |
| `category` | The category it books to, or `null`. |
| `transfer_account` | The account it makes a Transfer to, or `null`. A Rule has at most one of `category` and `transfer_account`. |
| `payee` | The payee it sets, or `null`. |
| `tags` | The IDs of the [tags](#tags) it adds to the whole of a transaction it matches, in their order, each once, at most 20 (`rule.too-many-tags`, `rule.duplicate-tag`). A Rule that, with its sub-Rules, sets no `category`, `transfer_account` or `payee` but adds tags only tags and never decides (D-827). May be left out when empty. Version 16 and later. |
| `sub_rules` | The Rules inside it, in their order. May be left out when empty. |

Rules sit at most 32 levels deep (`MAX_RULE_DEPTH`); deeper ones are refused when writing and when reading (`export.rules-too-deep`).

#### Conditions

Each condition is an object with `field`, `operator` and the keys that `field` and `operator` need:

| `field` | `operator` | Other keys |
|---|---|---|
| `other_party_name`, `other_party_iban`, `remittance_information` or `payee` | `contains`, `equals`, `starts_with`, `ends_with` or `matches` (a regular expression) | `text`: what to look for; `case_sensitive`: `true` or `false` |
| `amount` | `equals` | `amount` and `currency` |
| `amount` | `between` | `min`, `max` and `currency` |
| `amount` | `money_in` or `money_out` | none |
| `booking_date` | `between` | `first` and `last`, dates |
| `currency` | `is` | `currency` |
| `account` | `is` | `account`: an account's ID |

### Transactions

One object per transaction, sorted by booking date and ID.

| Key | Value |
|---|---|
| `id` | Its ID. |
| `date` | The booking date: the one date of the whole transaction, and the date each part's account shows unless the part has its own. |
| `payee` | Who was paid or paid, or `null`. Each part's account shows it unless the part has its own. |
| `currency` | The currency the transaction balances in (D-043). |
| `note` | What the user noted about the whole transaction, or `null`. Version 4 and later. |
| `entered` | The day it was entered into the book, if known, or `null`. Version 4 and later. |
| `locked` | `true` if the user locked it: no Rule changes it and the AI can't prepare a change to it, though the user still can by hand (D-1018). `false`, `null` or left out: not locked. Version 17 and later (D-1025). |
| `tags` | The [tags](#tags) on the whole transaction, by ID, in the user's order, each once: every part counts for them too (D-713). At most 20 (`store.tag-too-many`, `transaction`). May be left out when empty. Version 13 and later (D-712). |
| `tags_by_rule` | The tags of `tags` that a Rule added: objects with `tag`, the tag's ID, and `rule`, the Rule's ID, or `null` if that Rule was removed since. The other tags in `tags` the user added. May be left out when empty. Version 16 and later (D-827). |
| `tags_taken_off` | The IDs of the tags the user took off the whole transaction by hand, which the Rules never put back. A tag here is not in `tags`. May be left out when empty. Version 16 and later (D-827). |
| `attachments` | Links to the documents that belong to it, e.g. a receipt, in their order: objects with `link`, a path or URL that isn't empty, and `title`, text or `null`. The book keeps the link only, never the file. May be left out when empty. Version 4 and later. |
| `parts` | Its [parts](#parts): their amounts add up to zero. |

#### Parts

| Key | Value |
|---|---|
| `id` | Its ID. |
| `account` | The account or category it books to, or `null` for a part without a category yet. |
| `amount` | Its amount, in the transaction's currency. |
| `foreign` | For a part whose account is in another currency: an object with `amount`, the original amount, `currency`, the account's currency, and `rate`, the rate used, as an object like those in [`rates`](#rates), or `null` if none was recorded. Otherwise `null`. |
| `original` | For a part converted from a withdrawn currency, such as the German mark (D-077, D-104): an object with `amount`, the amount it had, `currency`, the withdrawn currency, which is listed in [`currencies`](#currencies), and `rate`, the fixed rate it was converted with, as an object like those in [`rates`](#rates): one unit of the currency that replaced it, in the part's `currency` or in its `foreign` amount's, costs `rate` units of the withdrawn one. A part with one has no `rate` in its `foreign` amount. Otherwise `null`. Version 2 and later. |
| `date` | The date the part's account shows it with, if not the transaction's: on the second side of a joined Transfer, the day that account's bank booked it (D-108). Otherwise `null`. Version 3 and later. |
| `payee` | The payee the part's account shows, if not the transaction's: on the second side of a joined Transfer, the one that side had (D-108). Otherwise `null`. Version 3 and later. |
| `note` | What the user noted about this part, or `null`. For a part booked to an account, the KMyMoney import puts the memo into `delivered` instead, as a bank's text. Version 4 and later. |
| `number` | A cheque or document number, or `null`. Version 4 and later. |
| `status` | `cleared` if the part was seen on the bank's side, `reconciled` if it was checked against a statement, or `null`. Version 4 and later. |
| `tags` | The IDs of the [tags](#tags) it carries, in their order, each at most once, at most 20 (`store.tag-too-many`, `part`). May be left out when empty. Version 4 and later. |
| `delivered` | What a bank or file delivered for it (D-083): an object with `bank_id`, `booking_date`, `value_date`, `other_party_name`, `other_party_iban` and `remittance_information`, each of them text or a date, or `null`. Otherwise `null`. |
| `booked_by_rule` | If a Rule booked it and may book it again when the user changes that Rule (D-088): an object with `rule`, the Rule's ID, or `null` if that Rule was removed since. Otherwise `null`. |

## Reading it back

A file is untrusted (AGENTS.md §8), so it is read strictly, and nothing is read from a file with a mistake. The checks run in this order, and the error names the place in the file, e.g. `transactions[3].parts[0].amount`, counting from 0 (`docs/ERROR_CODES.md`):

1. The size (`export.too-large`), whether it is JSON at all (`export.not-json`, with line and column), whether it is a complete export (`export.not-a-book`), and its version (`export.newer-version`).
2. The format: every key known (`export.unknown-value`), every required one there (`export.missing-value`), every value of the right kind (`export.bad-value`), every ID unique (`export.duplicate`), every amount in a listed currency (`export.unlisted-currency`), and every transaction balanced (`export.invalid-transaction`).
3. The book: the data goes into a new, empty book through the same functions the app uses, so every check they make applies too, e.g. that a category's parent exists, names are unique, and a closed account's balance is zero (the `store.` codes). If anything is refused, the new book stays empty and is removed again.

If a JSON object has the same key twice, the last one counts, as most JSON libraries do.

## Example

A book with one account, one category in one group, and one transaction:

```json
{
  "format": "kassensturz-book",
  "version": 17,
  "settings": {"rounding_mode": "half_away_from_zero", "history_keep_days": 30},
  "currencies": [
    {"code": "EUR", "minor_digits": 2}
  ],
  "institutions": [],
  "accounts": [
    {"id": "019a0000-0000-7000-8000-000000000001", "name": "Checking account", "kind": "asset", "currency": "EUR", "type": "checking", "closed": false, "parent": null, "number": null, "notes": null, "institution": null},
    {"id": "019a0000-0000-7000-8000-000000000002", "name": "Food", "kind": "expense", "currency": "EUR", "type": null, "closed": false, "parent": null, "number": null, "notes": null, "institution": null}
  ],
  "bank_links": [
    {"account": "019a0000-0000-7000-8000-000000000001", "iban": "DE89370400440532013000", "bank_code": null, "number": null, "last_fetched": "2026-10-05"}
  ],
  "views": [],
  "groups": [
    {
      "id": "019a0000-0000-7000-8000-000000000006",
      "name": "Daily needs",
      "kind": "expense",
      "members": [
        {"category": "019a0000-0000-7000-8000-000000000002"}
      ]
    }
  ],
  "hidden_categories": [],
  "budgets": [],
  "schedules": [],
  "recurring_moves": [],
  "payees": [],
  "tags": [],
  "rates": [],
  "rules": [],
  "transactions": [
    {
      "id": "019a0000-0000-7000-8000-000000000003",
      "date": "2026-10-05",
      "payee": "Bakery",
      "currency": "EUR",
      "note": null,
      "entered": null,
      "locked": false,
      "tags": [],
      "tags_by_rule": [],
      "tags_taken_off": [],
      "attachments": [],
      "parts": [
        {"id": "019a0000-0000-7000-8000-000000000004", "account": "019a0000-0000-7000-8000-000000000001", "amount": "-4.50", "foreign": null, "original": null, "date": null, "payee": null, "note": null, "number": null, "status": null, "tags": [], "delivered": null, "booked_by_rule": null},
        {"id": "019a0000-0000-7000-8000-000000000005", "account": "019a0000-0000-7000-8000-000000000002", "amount": "4.50", "foreign": null, "original": null, "date": null, "payee": null, "note": null, "number": null, "status": null, "tags": [], "delivered": null, "booked_by_rule": null}
      ]
    }
  ]
}
```

A longer example with every kind of value is the test file `crates/kassensturz-export/tests/golden/book/sample.json`.
