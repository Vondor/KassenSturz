# Error codes

KassenSturz's Rust crates never produce user-facing text (D-034). Every error in `kassensturz-core`, `kassensturz-store`, `kassensturz-import`, `kassensturz-export`, `kassensturz-bank`, `kassensturz-platform`, `kassensturz-report`, `kassensturz-ai-tools`, `kassensturz-plugin-api` and `kassensturz-plugin-host` turns into an error report (`kassensturz_core::ErrorReport`, through the `Report` trait):

- a **code**, such as `store.account-closed`;
- named, typed **parameters**, such as the account that is closed;
- for an error caused by another one, that **cause**, e.g. why the backup before an update failed.

The UI keeps one translated message per code and fills in the parameters (D-084).

The app's own checks of what the user typed, e.g. an amount in the wrong regional format, aren't errors of core or store: their codes start with `input.`, they live in `kassensturz-ui-bridge` and aren't listed here (D-089). The same goes for the app's own problems opening a book, whose codes start with `book.` (D-113), and for moving a book into another folder, whose codes start with `book-move.` (D-731; the store's `MoveRefused::code` and `MoveStep::code`, the messages in `BookMovePage.qml`).

This list is the reference for that. A test in `kassensturz-store` (`src/error/tests.rs`) checks it against the code of core and store, and one in `kassensturz-import` (`src/error/tests.rs`) against the `import.` codes, one in `kassensturz-export` (`src/error/tests.rs`) against the `export.` codes, and one in `kassensturz-bank` (`src/error/tests.rs`) against the `bank.` codes, and one in `kassensturz-platform` (`src/error/tests.rs`) against the `platform.` codes, and one in `kassensturz-ai` (`src/error/tests.rs`) against the `ai.` codes, and one in `kassensturz-ai-tools` (`src/error.rs`) against the `ai-tools.` codes, and one in `kassensturz-ai-chat` (`src/error.rs`) against the `ai-chat.` codes, and one in `kassensturz-report` (`src/error.rs`) against the `report.` codes, all with the same reader of this list (`kassensturz-store/src/error/list.rs`), so every code, parameter and keyword below exists, and every error is listed. An error added in a later step gets its row here in the same pull request.

## Rules

- **Codes are stable.** A code keeps its meaning. One that is no longer needed is retired, never given to another error. Before 0.1, codes can still change, like the book's layout (D-045).
- **Codes** are lowercase words joined by hyphens, in parts separated by dots. The first part says where the error comes from: `money`, `decimal`, `currency`, `transaction`, `transfer`, `rule` (core), `store`, `import`, `export`, `bank`, `platform`, `report`, `ai`, `ai-tools`, `plugin` or `plugin-host`. Damage found in a book starts with `store.corrupt`.
- **Parameters** are listed in the order the report gives them. A name ending in `?` is optional: the report leaves it out when it isn't known.
- **Parameter types** (`ErrorParam`):
  - Amounts (`Money`), currencies, dates and timestamps stay typed. The UI formats them for the user's locale (D-002, D-065) and shows timestamps in the user's time zone.
  - IDs of accounts, transactions, parts, rates and Rules stay IDs. The UI shows the account's or Rule's name, or the transaction's date and payee.
  - A **keyword** is one word from the list in the third column. The UI translates it like a code.
  - **Text** comes from a book or a file, e.g. a damaged date or the name of the computer a book is open on. It is data, may contain anything and is never part of a message. The UI shows it as plain text, never as markup or instructions (AGENTS.md §8).
- **Messages.** The fourth column is a suggested English message in the UI's words (`docs/GLOSSARY.md`, AGENTS.md §6: say what happened and what to do next). It isn't translated from here. The UI writes its own message in its source, where KI18n's tools extract it (D-034). Placeholders in braces are parameters.
- **Details** such as SQLite's error text are for logs only. They are in the error's `Debug` output, never in a report.

## Money and numbers (`kassensturz-core`)

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `money.currency-mismatch` | `expected`, `found` | | Amounts in {expected} and {found} can't be added up without an exchange rate. Enter a rate for the two currencies. |
| `money.overflow` | | | The amount is too large for KassenSturz to work with. Check the amount for extra digits. |
| `money.division-by-zero` | | | An amount can't be split into zero parts. Choose at least one part. |
| `decimal.malformed` | | | This isn't a number KassenSturz can read. Type digits with at most one decimal separator, such as 1.0856. |
| `decimal.too-many-digits` | `max` | | The number has more than {max} digits. Leave out some decimal places. |
| `decimal.too-many-decimal-places` | `max` | | The number has more than {max} decimal places. Leave out some of them. |
| `decimal.not-positive` | | | An exchange rate has to be more than zero. |
| `decimal.negative` | | | A price can't be below zero. |
| `currency.malformed-code` | | | A currency code is three capital letters, such as EUR or USD. |

## Transactions (`kassensturz-core`)

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `transaction.too-few-splits` | `found` | | A transaction needs to say where the money comes from and where it goes. Add an account or a category. |
| `transaction.mixed-currencies` | `expected`, `found` | | The amounts of a transaction have to be in one currency, here {expected}. For the part in {found}, give its amount in {expected} as well. |
| `transaction.duplicate-split-id` | `split` | | Two parts of the transaction are the same. Remove one of them. |
| `transaction.unbalanced` | `total` | | The parts don't add up: {total} is left over. Change an amount, or let KassenSturz put the rest into one part. |
| `transaction.overflow` | | | The amounts of the transaction add up to more than KassenSturz can work with. Check them for extra digits. |
| `transaction.unknown-split` | `split` | | This part isn't in the transaction anymore. Close the transaction and open it again. |
| `transaction.imported-without-account` | `split` | | Details from the bank belong to the part for the account the statement is for. Choose that account for the part. |
| `transaction.foreign-without-account` | `split` | | A part with an amount in another currency needs an account or category in that currency. Choose one, or remove the other amount. |
| `transaction.foreign-in-transaction-currency` | `split` | | The part's second amount is in the transaction's own currency. Remove it, or enter it in the account's currency. |
| `transaction.foreign-sign-mismatch` | `split` | | The part's two amounts point in different directions: one is money in, the other money out. Check the sign of one of them. |
| `transaction.rate-currency-mismatch` | `split` | | The exchange rate used for this part isn't between its two currencies. Choose a rate for these currencies. |
| `transaction.original-in-part-currency` | `split` | | The amount this part had before it was converted is in one of the part's own currencies, not in the withdrawn currency it was converted from. The file it came from is damaged; import it again from the original program. |
| `transaction.original-sign-mismatch` | `split` | | The amount this part had before it was converted points in the other direction than its amount now: one is money in, the other money out. The file it came from is damaged; import it again from the original program. |
| `transaction.original-with-foreign-rate` | `split` | | This part was converted from a withdrawn currency and also has an exchange rate for its amount in another currency, but a part keeps only one rate. The file it came from is damaged; import it again from the original program. |

## Transfers (`kassensturz-core`)

Joining the two sides of a Transfer between the user's own accounts into one transaction (D-087). `store.transfer` isn't a code of its own: the store reports these codes as they are.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `transfer.not-a-side` | `transaction` | | {transaction} can't be one side of a Transfer: it needs one part for one of your accounts and one other part, with or without a category, both in one currency. Choose a transaction from your bank that isn't broken down into more parts. |
| `transfer.same-transaction` | `transaction` | | A Transfer needs two transactions: money out of one account and into another. Choose the other side. |
| `transfer.same-account` | `account` | | Both transactions are in {account}. A Transfer moves money between two of your accounts. Choose the other account's transaction. |
| `transfer.amounts-differ` | `first`, `second` | | One side says {first}, the other {second}. The money taken out of one account has to be what arrived in the other. Choose the matching transaction. |
| `transfer.part-holds-more` | `transaction`, `what` | `note`, `number` | Joining {transaction} would take away its category part, and that part has its own {what}, different from the one on the account's part. Open the transaction, change the parts so only one {what} is left, then join them. |

A joined transaction that wouldn't add up is reported with its `transaction` code.

## Auto-categorization Rules (`kassensturz-core`)

A Rule that can't be used as it is (D-014, D-088). `store.rule` isn't a code of its own: the store reports these codes as they are. `condition` counts the Rule's conditions from 1, as the user sees them.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `rule.no-conditions` | `rule` | | {rule} has no conditions, so it would apply to every transaction. Add at least one condition. |
| `rule.empty-text` | `rule`, `condition` | | Condition {condition} of {rule} has no text to look for. Type some, or remove the condition. |
| `rule.bad-pattern` | `rule`, `condition` | | The pattern in condition {condition} of {rule} isn't one KassenSturz can use. Check its brackets and special characters, or look for plain text instead. |
| `rule.amount-range-reversed` | `rule`, `condition` | | In condition {condition} of {rule}, the lowest amount is above the highest. Swap them. For money going out, both are negative, such as −50.00 to −10.00. |
| `rule.amount-range-currencies` | `rule`, `condition` | | The two amounts in condition {condition} of {rule} are in different currencies. Use one currency for both. |
| `rule.date-range-reversed` | `rule`, `condition` | | In condition {condition} of {rule}, the last day is before the first. Swap them. |
| `rule.empty-payee` | `rule` | | {rule} would set an empty payee. Type the payee, or leave that action out. |
| `rule.too-many-tags` | `rule` | | {rule} adds more than 20 tags. Take some of them off the Rule. |
| `rule.duplicate-tag` | `rule` | | {rule} names the same tag twice. Take one of them off. |

## Books (`kassensturz-store`)

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `store.already-exists` | `file` | | There is already a file called {file}. Choose another name or another folder. Nothing was changed. |
| `store.not-found` | | | There is no book at this place. It may have been moved or renamed. Choose it again. |
| `store.book-not-empty` | | | A complete export can only be read into a new, empty book, and this one has something in it already. It wasn't changed. Choose a new book to read the export into. |
| `store.not-a-book` | | | This file isn't a KassenSturz book. It wasn't changed. Choose another file, or import it if it comes from another program. |
| `store.unsupported-layout` | `found`, `current` | | This book was made by a newer KassenSturz. Update KassenSturz to open it. It wasn't changed. |
| `store.older-layout` | `found`, `current` | | This book has the layout of an older KassenSturz. Open it in KassenSturz once, which updates it after a backup; then it can be read here. It wasn't changed. |
| `store.development-layout` | `found`, `current` | | This book was made by a test version of KassenSturz from before the Beta (D-045, D-536). Open it with that version, choose "Save the whole book" there, and start a new book from the saved file. It wasn't changed. |
| `store.locked` | `computer?`, `since?` | | This book is open on {computer} since {since}, or wasn't closed properly there. Close it there first. If that computer crashed, you can open it here anyway. Where the program that holds the lock may still run on this computer and either side has no file locks (D-776), the page doesn't offer "open anyway" and says to close KassenSturz there or restart the computer (`stillRunning` in the page's data, not a parameter of the code). |
| `store.backup-failed` | | | KassenSturz couldn't make a backup before updating this book, so it left the book as it was. The detail below says why. Free up space or check the backup folder, then try again. |
| `store.write-failed` | | | The book's folder stopped accepting changes, for example because the drive was disconnected or the access ended. The change was taken back and the book isn't written to anymore. Reconnect the drive or choose the folder again, then open the book. |
| `store.lock-lost` | | | Another program took this book over, so your change wasn't saved. Close the book and open it again. For a book open without file locks (D-776) and, since B-306 (D-798), for one with them: its lock file is gone or belongs to another program, e.g. because the book was opened with "open anyway" on another computer. Checked before every change, and by the UI every two seconds and when the window gets the focus (B-306 part 2): the book is then closed and a page says it is open on another computer now. |
| `store.locks-unsupported` | | | The book's folder doesn't let KassenSturz lock files (typically a network share, such as a cifs mount with byte-range locks), so the book wasn't opened: two programs could write to it at once and damage it. Copy the book to a folder on this computer and open it from there, or ask whoever set up the share to allow file locks. Found when the book is opened, not at the first save (B-304). Not for a snap's portal folders: those open without file locks (D-776). |
| `store.unfinished-save` | | | The book's last save was cut short (KassenSturz was killed or the computer lost power during it), and KassenSturz couldn't take that save back, neither in the book's folder nor through a private copy, so the book wasn't opened and wasn't changed. Nothing is lost: what taking it back needs is in the file next to the book whose name ends in `-journal`, which must stay with it. Copy the book together with that file to a folder on this computer and open it from there. Opening normally takes such a save back by itself; through the Flatpak's document portal, where SQLite can't, a private copy does it and the cut-short pair is kept beside the book as `<name>.cut-short-<id>` (B-364). |
| `store.journal-mode-refused` | `mode` | | The book's file couldn't be set up safely, so KassenSturz didn't open it. Copy the book to a local folder and open it from there. |
| `store.unlisted-currency` | `currency` | | KassenSturz doesn't know the currency {currency}. Choose a current currency. |
| `store.withdrawn-currency` | `currency` | | {currency} isn't used any more: another currency replaced it at a fixed rate. Choose the currency that replaced it. |
| `store.unknown-currency` | `currency` | | The currency {currency} isn't used in this book yet. Add it first. |
| `store.unknown-account` | `account` | | This account or category isn't in the book anymore. It may have just been removed. |
| `store.empty-account-name` | | | Give the account a name. |
| `store.account-name` | `reason`, `max_chars` | `line-break`, `invisible`, `too-long` | The name can't be kept: it must fit on one line (`line-break`), can't hold a character that shows as nothing, such as a zero-width space (`invisible`), and can have at most {max_chars} characters (`too-long`). Type the name again (B-272). |
| `store.incomplete-bank-link` | `account` | | To link {account} to your bank, KassenSturz needs the bank account's IBAN, or its bank code with its account number. |
| `store.bank-account-already-linked` | `existing` | | {existing} is already linked to this bank account. Remove that link first, or choose another bank account. |
| `store.not-linked` | `account` | | {account} isn't linked to a bank account yet. Link it first, then fetch. |
| `store.unknown-view` | `view` | | This view or dashboard doesn't exist (any more). Choose one from the list. |
| `store.view-name-taken` | `name` | | There is already a view or dashboard called {name}. Choose another name. |
| `store.view-document-invalid` | `reason` | `not-json`, `not-an-object`, `wrong-format`, `bad-version`, `bad-kind`, `bad-name` | This isn't a view or dashboard KassenSturz can keep. Nothing was changed. Create it again in the app or use a file made by KassenSturz. |
| `store.view-document-too-big` | `max_bytes` | | This view or dashboard is bigger than {max_bytes} bytes, more than KassenSturz keeps in a book. Leave out some components. |
| `store.unknown-group` | `group` | | This group doesn't exist (any more). Choose one from My groups. |
| `store.group-name-taken` | `name` | | There is already a group or a category called {name}. Choose another name, so a chart or a formula can tell them apart. |
| `store.group-name-too-long` | `max_chars` | | A group's name can have at most {max_chars} characters. Choose a shorter name. |
| `store.group-wrong-kind` | `name` | | {name} doesn't fit this group: a group of money spent takes only categories and groups of money spent, a group of money received only those of money received. Take it out, or put it in a group of its kind. |
| `store.group-loop` | `name` | | {name} would end up inside itself. Take out the group that contains it. |
| `store.group-too-deep` | `max_levels` | | Groups can go at most {max_levels} levels deep: a group, a group inside it, and so on. Put the categories into this group directly instead. |
| `store.too-many-groups` | `max` | | A book keeps at most {max} groups. Remove a group you no longer need, then try again. |
| `store.too-many-group-members` | `max` | | A group can have at most {max} members. Put some of them into another group, and then that group into this one. |
| `store.budget-unknown` | `budget` | | This budget doesn't exist (any more). It may have just been deleted. |
| `store.budget-not-spending` | `category` | | {category} isn't a spending category, so it can't have a budget. Choose a category of money spent. |
| `store.budget-overlap` | `category` | | {category} already has a budget for some of these days that counts the same accounts. A category's money is in one budget at a time: change or stop the other one first, start this one after it ends, or count other accounts in it. |
| `store.budget-amount` | `reason` | `zero`, `too-large`, `currency` | The planned amount can't be kept: it must be more than zero (`zero`), it is larger than KassenSturz can add up over the budget's periods (`too-large`), or it isn't in the categories' currency (`currency`). Enter another amount. |
| `store.budget-period` | `reason` | `not-period-start`, `not-period-end`, `ends-before-starts`, `no-last-day`, `too-long`, `carry-over-on-range`, `amount-before-start`, `amount-after-end`, `first-amount-missing`, `amount-twice`, `before-current-period`, `counts-before-start`, `counts-twice` | The budget's days don't fit: a monthly, quarterly or yearly budget starts on the first day of one and ends on the last day of one, and a change applies from the start of one of its periods (`not-period-start`, `not-period-end`); the last day can't be before the first (`ends-before-starts`); a budget for some days needs its last day (`no-last-day`) and covers at most 100 years (`too-long`), and it has no next period to carry anything into (`carry-over-on-range`); a change can't apply before the budget starts or after it ends (`amount-before-start`, `amount-after-end`); in a file, the first amount starts with the budget and each period has one amount, oldest first (`first-amount-missing`, `amount-twice`); what a budget counts changes from the current period on, so earlier periods keep their results (`before-current-period`, D-689), and in a file its first set starts with the budget and each day has one set, oldest first (`counts-before-start`, `counts-twice`). Choose other days. |
| `store.budget-choice` | `reason` | `no-category`, `category-twice`, `currencies`, `account-twice`, `not-own-account` | The budget's categories or accounts don't fit: it needs at least one spending category (`no-category`), each once (`category-twice`), all in one currency (`currencies`); each account once (`account-twice`), and only your own accounts, not a category (`not-own-account`). Choose the categories and accounts again. |
| `store.budget-name` | `reason`, `max_chars` | `too-long`, `line-break` | The budget's name can't be kept: it can have at most {max_chars} characters (`too-long`) and must fit on one line (`line-break`). Choose a shorter name, or leave it empty to call the budget by its categories (D-664). |
| `store.budget-too-many` | `limit`, `max` | `budgets`, `amounts`, `categories`, `accounts`, `counts` | A book keeps at most {max} budgets (`budgets`), a budget at most {max} changes of its amount (`amounts`) and of what it counts (`counts`), and at most {max} categories (`categories`) and {max} accounts (`accounts`). Delete a budget you no longer need, change the amount from an earlier period on, or choose fewer categories or accounts. |
| `store.duplicate-account-name` | `existing`, `name` | | {existing} already has this name. Choose another one, so you can tell them apart. `name` is the name both have, for when {existing} can't be named, e.g. after a new book from a file was taken back (B-283). |
| `store.account-type-mismatch` | `account_type`, `kind` | | {account_type} doesn't fit this kind of account. Choose another type. |
| `store.not-an-account` | `account` | | {account} is a category, not an account. Choose an account. |
| `store.stated-balance-currency-mismatch` | `account`, `account_currency`, `currency` | | {account} counts in {account_currency}, the balance you stated is in {currency}. State it in the account's currency. |
| `store.account-closed` | `account` | | {account} is closed. Open it again to add or change its transactions. |
| `store.nothing-moves` | `account` | | Every part of this transaction is in {account}, so no money moves. Choose another account or category for one of them (B-270). |
| `store.zero-amount` | | | This transaction is 0.00, so no money moves. Enter its amount (B-270; a bank's entry of 0.00 is kept as the bank delivered it). |
| `store.account-not-empty` | `account`, `balance` | | {account} still has {balance}. Move the money to another account first, then close it. |
| `store.category-in-use` | `category`, `used_by` | `subcategories`, `transactions`, `rules`, `budgets`, `schedules` | {category} can't be deleted because {used_by} use it. A category can only be deleted when nothing uses it; for `budgets`, delete its budget first (D-345); for `schedules`, give the planned payment another category or remove it (D-769). |
| `store.not-a-category` | `account` | | {account} is an account, not a category. Only categories sit inside other categories. |
| `store.parent-not-a-category` | `parent` | | {parent} isn't a category. Choose a category to put this one inside. |
| `store.parent-not-an-account` | `parent` | | {parent} isn't an account. An account can only be grouped under another account. |
| `store.unknown-institution` | `institution` | | This bank isn't in the book anymore. It may have just been removed. |
| `store.unknown-tag` | `tag` | | This tag isn't in the book anymore. It may have just been removed. |
| `store.empty-name` | | | Give it a name. |
| `store.duplicate-payee-name` | `existing` | | {existing} already has this name. Choose another one, so you can tell them apart. |
| `store.duplicate-tag-name` | `existing` | | {existing} already has this name. Choose another one, so you can tell them apart. |
| `store.tag-name` | `reason`, `max_chars` | `too-long`, `line-break` | The tag's name can't be kept: it can have at most {max_chars} characters (`too-long`) and must fit on one line (`line-break`). Choose a shorter name (D-712). |
| `store.tag-too-many` | `limit`, `max` | `transaction`, `part`, `book` | A transaction (`transaction`) and each of its parts (`part`) can carry at most {max} tags, and a book can have at most {max} tags (`book`). Take a tag away, or merge two tags you use for the same thing (D-712). |
| `store.tag-merged-into-itself` | `tag` | | A tag can't be merged into itself. Choose another tag to merge it into (D-712). |
| `store.parent-kind-mismatch` | `parent`, `parent_kind`, `kind` | | Income categories go inside income, spending categories inside spending. Choose another category. |
| `store.parent-currency-mismatch` | `parent`, `parent_currency`, `currency` | | {parent} counts in {parent_currency}, this category in {currency}. Choose a category in the same currency. |
| `store.category-inside-itself` | `account` | | {account} can't go inside itself or one of its own subcategories. Choose another place. |
| `store.unknown-transaction` | `transaction` | | This transaction isn't in the book anymore. It may have just been removed. |
| `store.transaction-id-in-use` | `transaction` | | This transaction is in the book already. |
| `store.split-id-in-use` | `split` | | This part belongs to another transaction already. |
| `store.split-currency-mismatch` | `account`, `account_currency`, `split_currency` | | {account} counts in {account_currency}, but this part's amount is in {split_currency}. Enter the amount in {account_currency} as well. |
| `store.imported-split-changed` | `split` | | This part came from your bank or a file, so its account, amount and details stay as they were delivered. You can change the other parts. |
| `store.delivered-kept` | | | KassenSturz keeps what your bank or a file delivered exactly as it came, so this change wasn't made and nothing was lost. This is a mistake in KassenSturz or in another program that changed the book; please report it. |
| `store.original-changed` | `split` | | This part was converted from a currency that isn't used any more, so its amount stays as it was converted, with the amount it had before. You can choose another account or category in the same currency, or change the other parts. |
| `store.unknown-rule` | `rule` | | This Rule isn't in the book anymore. It may have just been removed. |
| `store.rule-id-in-use` | `rule` | | This Rule is in the book already. |
| `store.empty-rule-name` | | | Give the Rule a name. |
| `store.hidden-text` | `field`, `reason` | `rule-name`, `payee`; `line-break`, `invisible` | This Rule's name (`rule-name`) or payee (`payee`) can't be kept: it must fit on one line (`line-break`) and hold no character that can't be seen or turns the text around, such as a zero-width space or a right-to-left override (`invisible`), so it can't look like another. Type it again instead of pasting it (B-272). A payee a bank delivered is kept as it is. |
| `store.duplicate-rule-name` | `existing` | | {existing} already has this name here. Choose another one, so you can tell them apart. |
| `store.rule-inside-itself` | `rule` | | {rule} can't go inside itself or one of its own sub-Rules. Choose another place. |
| `store.rule-needs-category` | `account` | | {account} isn't a category. Choose a category, or let the Rule make a Transfer to move the money into one of your accounts. |
| `store.transfer-suggested` | `transaction` | | {transaction} looks like one side of a Transfer between your accounts, so the Rules left it alone. Decide on the Transfer first, then run the Rules again. |
| `store.fits-monthly-move` | `transaction` | | {transaction} fits a monthly move you asked KassenSturz to join by itself, so the Rules left it alone: its other side comes from your other account's statement (D-749). Import that statement, sort it by hand, or remove the move in Accounts › Monthly moves. |
| `store.recurring-move-unknown` | `move` | | This monthly move isn't remembered (any more). It may have just been removed. |
| `store.recurring-move-exists` | `existing` | | KassenSturz already joins this move by itself: the same two accounts, the same amount and the same other party. Remove the old one first in Accounts › Monthly moves to remember it for another day. |
| `store.recurring-move-invalid` | `reason` | `same-account`, `amount`, `day`, `currency` | This move can't be joined by itself: the money must move between two different accounts (`same-account`), by an amount of more than zero (`amount`), on a day of the month from 1 to 31 (`day`), and both accounts must be in the amount's currency (`currency`; a move between currencies stays one you confirm). |
| `store.transfer-not-suggested` | `outgoing`, `incoming` | | {outgoing} and {incoming} are no longer a suggested move between your accounts, perhaps because one of them changed. They were left as they are; join them one by one if they belong together. |
| `store.schedule-unknown` | `schedule` | | This planned payment isn't in the book anymore. It may have just been removed. |
| `store.schedule-invalid` | `reason` | `name`, `amount-zero`, `every-range`, `end-before-start`, `tolerance-range`, `party`, `booked-amount` | This planned payment can't be kept as it is: it needs a name of 1 to 60 characters on one line (`name`), an amount other than zero (`amount-zero`), a repeat of every 1 to 52 weeks, months or years (`every-range`), an end on or after its first date (`end-before-start`), an allowed difference smaller than the amount (`tolerance-range`), and a payee name or IBAN of at most 140 characters (`party`). To book it, the amount can't be zero and must go the same way as the plan, in its currency (`booked-amount`). |
| `store.schedule-account-closed` | `account` | | {account} is closed, so it gets no new planned payment and no new entry. Reopen it first; its planned payments go on then. |
| `store.schedule-currency-differs` | `account`, `currency` | | {account} doesn't count in {currency}. A planned payment is in its account's currency. |
| `store.schedule-category` | `category` | | {category} isn't a category in the planned payment's currency. Choose another one, or none. |
| `store.schedule-too-many` | `max` | | A book holds at most {max} planned payments. Remove one you don't need any more first. |
| `store.schedule-occurrence-unknown` | `schedule`, `due_on` | | This planned payment isn't due on {due_on}. It may have just been changed. |
| `store.schedule-occurrence-decided` | `schedule`, `due_on` | | This payment of {due_on} was matched or skipped already, so nothing was changed. To take a match back, use Undo; to expect a skipped payment again, take the skip back. |
| `store.schedule-entry-taken` | `transaction` | | {transaction} is matched to a planned payment already. Each entry pays one planned payment. |
| `store.schedule-entry-not-fitting` | `transaction` | | {transaction} can't pay this planned payment: it must be in the plan's account, in its currency, with the money going the same way, and not a move between your own accounts. |
| `store.unknown-rate` | `rate` | | This exchange rate isn't in the book anymore. It may have just been removed. |
| `store.rate-within-one-currency` | `currency` | | An exchange rate is between two different currencies. Choose another currency than {currency}. |
| `store.changeover-rate` | | | This is the fixed rate a currency was replaced at. It stays with the amounts converted with it and isn't added to the exchange rates. |
| `store.no-rate` | `from`, `to`, `date` | | There is no exchange rate from {from} to {to} on or before {date}. Enter one. |
| `store.duplicate-rate` | `existing` | | There is already a rate for these currencies on this day. Change that one instead. |
| `store.date-out-of-range` | `date` | | KassenSturz can't store {date}. Choose a date in the year 1 or later. |
| `store.amount-overflow` | | | The amounts add up to more than KassenSturz can work with: one amount, the amounts of a book in one currency together, or a planned payment repeated over the years a forecast looks at (B-269). Nothing was changed. Check them for extra digits. |
| `store.io` | `kind` | `not-found`, `permission-denied`, `already-exists`, `read-only`, `storage-full`, `quota-exceeded`, `file-too-large`, `other` | The file couldn't be read or written. Not found: it was moved or removed. Permission denied or read-only: choose a folder you can write to. Storage full or quota exceeded: free up space. File too large: the drive can't hold files this big. |
| `store.database` | | | Something went wrong reading or writing the book. Try again. If it keeps happening, restore a backup. A full drive is never reported this way but as `store.io` with `storage-full` (B-282). The developer log writes it with SQLite's kind of error after it, e.g. `store.database.io` (B-364). |

### Backup copies and restoring a backup (`kassensturz-ui-bridge`, #806)

Codes the Settings page and the restore page turn into words. None of them stops a backup in KassenSturz's own folder or the book from opening.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `backup-copy.missing` | | | The folder for copies isn't there right now, so no copy was saved there. Your book and the backups on this computer are fine. Plug in the USB stick or drive and choose Try again, or choose another folder. |
| `backup-copy.full` | | | The disk with the folder for copies is full. Your book and the backups on this computer are fine. Make room there and try again, or choose another folder. |
| `backup-copy.read-only` | | | KassenSturz may not write to the folder for copies. Your book and the backups on this computer are fine. Choose another folder. |
| `backup-copy.same-folder` | | | The chosen folder is KassenSturz's own backup folder. Choose a folder on another drive, for example a USB stick. |
| `backup-copy.not-saved` | | | The choice couldn't be saved in the settings. Check that the settings folder can be written to, then choose again. |
| `backup-copy.failed` | | | No copy could be saved in the folder for copies. Your book and the backups on this computer are fine. Try again, or choose another folder. |
| `restore.no-book` | | | No book is open, so there is nothing to restore. Open a book first. |
| `restore.not-listed` | | | The backup isn't in the list any more. The book wasn't changed. Choose another one. |
| `restore.not-usable` | | | The backup is damaged, or a newer KassenSturz made it. The book wasn't changed. Choose another backup. |
| `restore.no-backup-first` | | | KassenSturz couldn't save the book as it is now, so it restored nothing. Make room on this computer and try again. |
| `restore.lock-lost` | | | Another computer took this book over, so KassenSturz restored nothing. Close the book and open it again first. Checked before the backup of the book as it is now is made (B-342, D-798). |
| `restore.failed` | | | The backup couldn't be put in place, so the book is as it was. Check that the book's folder can be written to, then try again. |

## Damaged books (`kassensturz-store`)

Data in the book breaks one of KassenSturz's rules, for example because another program changed it (D-046). The UI can show one message for all of these: "This book is damaged. Restore a backup." It can add the detail below for support.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `store.corrupt.bad-account-kind` | `found` | | An account has a kind that doesn't exist. |
| `store.corrupt.bad-account-type` | `found` | | An account has a type that doesn't exist. |
| `store.corrupt.account-type-mismatch` | `account` | | {account}'s type doesn't fit its kind. |
| `store.corrupt.half-stated-balance` | `account` | | {account} has a stated balance without its day, or a day without the balance. |
| `store.corrupt.bad-category-tree` | `account` | | {account} sits in the wrong place in the category tree. |
| `store.corrupt.bad-currency-code` | `found` | | A currency code isn't three capital letters. |
| `store.corrupt.bad-date` | `found` | | A date isn't a valid calendar date. |
| `store.corrupt.bad-minor-digits` | `found` | | A currency has an impossible number of decimal places. |
| `store.corrupt.bad-rate` | `rate` | | An exchange rate has too many digits or decimal places. |
| `store.corrupt.bad-rate-source` | `found` | | An exchange rate comes from a source that doesn't exist. |
| `store.corrupt.missing-settings` | | | The book's settings are missing. |
| `store.corrupt.bad-rounding-mode` | `found` | | The book's rounding setting doesn't exist. |
| `store.corrupt.currency-mismatch` | `transaction` | | A part of {transaction} is in another currency than its account. |
| `store.corrupt.bad-split` | `split` | | A part of a transaction is incomplete. |
| `store.corrupt.bad-part-status` | `found` | | A part of a transaction has a status that doesn't exist. |
| `store.corrupt.bad-payee` | `payee` | | {payee}'s details contradict each other. |
| `store.corrupt.invalid-transaction` | `transaction` | | {transaction} doesn't add up. The detail below says why. |
| `store.corrupt.broken-references` | | | Something in the book refers to an account or a transaction that isn't there. |
| `store.corrupt.bad-action` | `found` | | The change history names a change that doesn't exist. |
| `store.corrupt.bad-timestamp` | `found` | | A time in the change history isn't a valid time. |
| `store.corrupt.bad-history-retention` | `found` | | The book keeps its change history for an impossible number of days. |
| `store.corrupt.bad-rule` | `rule` | | {rule} or one of its conditions has values that don't fit together. |
| `store.corrupt.bad-rule-tree` | `rule` | | {rule} sits in the wrong place in the list of Rules. |
| `store.corrupt.bad-schedule` | `schedule` | | A planned payment, or what is stored about one of its payments, has values that don't fit together. |
| `store.corrupt.unexpected-layout` | | | The book holds tables, triggers or other parts a KassenSturz book doesn't have, or lacks some of its own, probably because another program changed it. It wasn't opened, so nothing in it ran. |
| `store.corrupt.damaged-file` | | | SQLite finds the book's file damaged, e.g. a page it can't read after a failing drive or a sync that cut the file short. The book wasn't opened or changed; the page names the newest backup (B-291). |
| `store.corrupt.unbalanced-transaction` | | | The parts of at least one transaction don't add up to zero, or a part converted with a stored exchange rate no longer fits that rate, e.g. because a number in the file was changed, so a figure from the book would be wrong; or the amounts of one currency add up to more than KassenSturz can work with (B-269, B-416). The book wasn't opened or changed; the page names the newest backup (B-291). |
| `store.corrupt.history-mismatch` | | | The change history doesn't fit what is in the book, e.g. because another program changed the book, so the change can't be undone or redone. Nothing was changed; Clean up history removes the history that doesn't fit. |

## Importing files (`kassensturz-import`)

A file from a bank or another program couldn't be read (D-091), or what it holds doesn't fit the account it was to go into (`kassensturz-pipeline`, which adds no codes of its own and passes on those of the store, D-092). Nothing was imported, so the book is unchanged. Where a code has `line?`, it is the line of the file the problem is on, counted from 1, if the importer knows it; the UI adds "on line {line}" to the message. Text in `found` is what the file says, shown as data (AGENTS.md §8).

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `import.io` | `kind` | `not-found`, `permission-denied`, `is-a-directory`, `other` | The file couldn't be read. Not found: it was moved or removed. Permission denied: choose a file you may read. Is a directory: choose a file inside the folder. Nothing was imported. |
| `import.file-too-large` | `max_bytes` | | The file is larger than {max_bytes}, too large to be a statement or a book KassenSturz can read safely. Check that it's the right file. Nothing was imported. |
| `import.too-deeply-nested` | `max`, `line?` | | The file nests more than {max} levels deep, which no bank file does. It may be damaged. Download it again. Nothing was imported. |
| `import.too-many-entries` | `max` | | The file has more than {max} entries. Download a shorter period and import each part. Nothing was imported. |
| `import.stopped` | | | KassenSturz was asked to quit (a logout, a shutdown) while it imported, so it stopped. Nothing was imported; import the file again (B-362). |
| `import.cancelled` | | | The user cancelled the import while it ran. Nothing was imported (B-362). The import screens go back a step instead of showing it. |
| `import.text-too-long` | `max_bytes`, `line?` | | A text in the file is longer than {max_bytes}, which no bank file has. It may be damaged. Download it again. Nothing was imported. |
| `import.malformed` | `line?` | | The file isn't in the format chosen, or it is damaged. Check the format, or download the file again. Nothing was imported. |
| `import.bad-amount` | `found`, `line?` | | {found} should be an amount, but it isn't one KassenSturz can read. Check the format, or download the file again. Nothing was imported. |
| `import.bad-date` | `found`, `line?` | | {found} should be a date, but it isn't one KassenSturz can read in the order of day, month and year chosen for the file. Check that order, or download the file again. Nothing was imported. |
| `import.wrong-encoding` | `encoding`, `line?` | `utf-8`, `windows-1252`, `iso-8859-15` | The file has a character that doesn't exist in {encoding}, so it is written in another text encoding. Choose the one your bank names for the file; for German banks it is often Windows-1252. Nothing was imported. |
| `import.encoding-contradiction` | `declared`, `line?` | | The file says it is written in {declared}, but its text isn't. It may have been saved again by another program. Download it again, or save it in UTF-8. Nothing was imported. |
| `import.unsupported-encoding` | `found` | | The file is written in the text encoding {found}, which KassenSturz doesn't read. Download it again in UTF-8, or save it in UTF-8 or UTF-16. Nothing was imported. |
| `import.column-not-found` | `column`, `line?` | | The file has no column called {column}. Your bank may have changed its file: check which column holds what. Nothing was imported. |
| `import.column-not-unique` | `column`, `line?` | | The file has more than one column called {column}, so KassenSturz can't tell which one is meant. Choose the column by its number. Nothing was imported. |
| `import.bad-settings` | `line?` | | The settings for reading the file are incomplete or contradict each other, e.g. no column for the amount. Check which column holds what; {line} is the line of the settings file. Nothing was imported. |
| `import.too-many-decimal-places` | `found`, `currency`, `line?` | | The amount {found} has more decimal places than {currency} has. KassenSturz never rounds what a bank delivered, so nothing was imported. Check the file's currency. |
| `import.amount-too-large` | `found`, `line?` | | The amount {found} is too large for KassenSturz to work with. The file may be damaged. Nothing was imported. |
| `import.unknown-currency` | `currency`, `line?` | | The file uses the currency {currency}, which KassenSturz doesn't know. Nothing was imported. |
| `import.currency-mismatch` | `expected`, `found` | | The file has an amount in {found} in a statement for an account in {expected}, so its entries can't be added up. Nothing was imported. |
| `import.account-currency-differs` | `account`, `account_currency`, `statement_currency` | | The statement is in {statement_currency}, but {account} counts in {account_currency}. Choose an account in {statement_currency}. Nothing was imported. |
| `import.replaced-currency-differs` | `account`, `account_currency`, `statement_currency`, `successor` | | The statement is in {statement_currency}, which {successor} replaced, but {account} counts in {account_currency}. Choose an account in {successor}: the amounts are converted into it. Nothing was imported. |
| `import.successor-needed` | `currency` | | The file uses {currency}, a currency KassenSturz doesn't know, most likely one that another currency replaced long ago. Say which current currency replaced it, at what rate and from which day, and import the file again. Nothing was imported. |
| `import.successor-not-current` | `currency`, `successor` | | {successor} isn't a currency in use today, so {currency} can't be converted into it. Give the current currency that replaced it in the end, with the rate into that one. Nothing was imported. |
| `import.decimal-places-differ` | `currency`, `book`, `file` | | The file counts {currency} with {file} decimal places, your book with {book}, so its amounts can't be read safely. KassenSturz never moves the decimal point of what a bank delivered, so nothing was imported. |

## Exporting files (`kassensturz-export`)

Data couldn't be written to a file (D-099), or a complete export couldn't be read back (D-100, `docs/EXPORT_FORMAT.md`). The `path` of a reading error names the place in the file, e.g. `transactions[3].parts[0].amount`, counting from 0. `kassensturz-pipeline` gathers the data and fills a new book with what was read, and adds no codes of its own; its store errors keep their `store.` codes.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `export.io` | `kind` | `not-found`, `permission-denied`, `is-a-directory`, `disk-full`, `other` | The file couldn't be written. Not found: the folder doesn't exist, so choose another. Permission denied: choose a folder you may write to. Is a directory: type a file name after the folder. Disk full: free some space or choose another drive. No file was left behind. |
| `export.already-exists` | `file` | | The file {file} exists already. KassenSturz never overwrites a file, so choose another name, or move the old file away first. Nothing was exported. |
| `export.bad-settings` | | | The settings for the file contradict each other, e.g. a comma as both the separator and the decimal mark. Choose a semicolon or a tab as the separator, or a point as the decimal mark. Nothing was exported. |
| `export.currency-mismatch` | `expected`, `found` | | An amount in {found} was to be written for an account in {expected}, so the file would add up wrongly. This is a mistake in KassenSturz; please report it. Nothing was exported. |
| `export.bad-decimal-places` | `currency`, `digits` | | {currency} has {digits} decimal places in this book, more than an amount can have, so it can't be written exactly. This is a mistake in KassenSturz or in the book; please report it. Nothing was exported. |
| `export.wrong-kind` | | | The chosen format can't hold this data, e.g. a whole book as CSV. This is a mistake in KassenSturz; please report it. Nothing was exported. |
| `export.unlisted-currency` | `currency`, `path?` | | An amount is in {currency}, but the book's list of currencies doesn't have it, so its decimal places aren't known. In a complete export being read, {path} says where. Correct the file, or report it if KassenSturz wrote it. Nothing was exported or read. |
| `export.mark-without-part` | `split` | | A part is marked as booked by a Rule, but no transaction has it. This is a mistake in KassenSturz; please report it. Nothing was exported. |
| `export.unlisted-tag` | `split`, `tag` | | A part carries a tag the book doesn't list. This is a mistake in KassenSturz: nothing was exported. |
| `export.tag-mark-without-tag` | `transaction`, `tag` | | A transaction's tag is marked as added by a Rule or as taken off, but that doesn't fit the transaction's tags. This is a mistake in KassenSturz: nothing was exported. |
| `export.rules-too-deep` | `max` | | Rules sit inside each other more than {max} levels deep, more than a complete export can hold. Move some of them up a level and try again. Nothing was exported or read. |
| `export.too-large` | `max` | | The file is larger than a complete export can be ({max} bytes), so it wasn't read. Check that it is the right file. |
| `export.not-json` | `line`, `column` | | This file isn't a complete export: it isn't JSON, or it is cut off, at line {line}, column {column}. Choose the file KassenSturz exported, or export the book again. Nothing was read. |
| `export.not-a-book` | | | This file isn't a complete export of a KassenSturz book. Choose a file that KassenSturz exported with "Export the whole book". Nothing was read. |
| `export.newer-version` | `version` | | This complete export was written by a newer KassenSturz (format version {version}). Update KassenSturz to read it. Nothing was read. |
| `export.missing-value` | `path` | | The complete export lacks {path}, which every export has. The file may have been changed by hand or by another program. Correct it, or export the book again. Nothing was read. |
| `export.unknown-value` | `path` | | The complete export has {path}, which KassenSturz doesn't know, so reading it would leave something out. Remove it, or update KassenSturz if a newer one wrote the file. Nothing was read. |
| `export.bad-value` | `path`, `expected` | `object`, `list`, `text`, `number`, `yes-or-no`, `null`, `id`, `date`, `amount`, `currency`, `rate`, `keyword` | In the complete export, {path} isn't what it should be: an object, a list, text, a whole number in its range, true or false, null (because another value rules it out), an ID, a date like 2026-10-05, an amount like -12.50 with at most the currency's decimal places, a currency code like EUR, an exchange rate like 1.0856, or one of the words the format lists for it (`docs/EXPORT_FORMAT.md`). Correct it, or export the book again. Nothing was read. |
| `export.duplicate` | `path` | | In the complete export, {path} has the same ID as an entry before it, or names a currency twice. Correct it, or export the book again. Nothing was read. |
| `export.invalid-transaction` | `path` | | In the complete export, the transaction at {path} doesn't add up or contradicts itself; the detail below says how. Correct it, or export the book again. Nothing was read. |

## Bank connections (`kassensturz-bank`)

A bank connection couldn't be used, or what the bank delivered couldn't be turned into a statement (D-053, D-141, D-145). Nothing was imported, so the book is unchanged; the fetch can be tried again. No report ever carries a PIN, a TAN or a login name: logins are named by their ID (threat T-02 in `docs/THREAT_MODEL.md`). A bank's own message (`text`) is data the user may read, never an instruction (AGENTS.md §8).

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `bank.not-installed` | | | Bank connections need AqBanking, a free program KassenSturz uses to talk to banks, and it isn't installed on this computer. Install it from your distribution (the Flatpak brings it along), or import a file from your bank instead. |
| `bank.too-old` | `library`, `found`, `minimum` | `aqbanking`, `gwenhywfar` | The installed {library} is version {found}; KassenSturz needs {minimum} or newer. Update it, or import a file from your bank instead. |
| `bank.not-registered` | | | This copy of KassenSturz has no registration with the banks' FinTS system, so it can't connect to a bank; the official releases have one (D-745). Import a file from your bank instead. |
| `bank.malformed-registration` | | | The FinTS product registration number typed isn't 25 letters and digits. Check it against the registration letter and type it again (D-260). |
| `bank.malformed-iban` | | | This isn't an IBAN. It has two letters, two digits and then up to 30 letters or digits, e.g. DE89 3704 0044 0532 0130 00; spaces don't matter. Check it against what your bank shows. |
| `bank.unknown-login` | `login` | | This bank login no longer exists in KassenSturz. Set it up again. |
| `bank.unknown-account` | `account` | | Your bank doesn't list the bank account this account is linked to for this login anymore. Link the account to another bank account, or connect the bank again in Settings. |
| `bank.no-bank-account` | | | None of your bank logins lists the bank account this account is linked to. Connect the bank again in Settings, or link the account to another bank account. |
| `bank.securities-account` | | | This account is linked to a securities account (depot) at your bank. KassenSturz can't get securities accounts yet, so nothing was fetched for it. Unlink it on the Get new transactions page if you don't want it tried again. |
| `bank.pin-needed` | | | Your bank asks for your PIN. Type it to continue. |
| `bank.pin-rejected` | | | Your bank says the PIN is wrong. KassenSturz has forgotten the PIN it had, so it won't be sent again. Check it and type it again; after a few wrong PINs a bank blocks the login. |
| `bank.pin-rejected-still-saved` | `entry` | | Your bank says the PIN is wrong. KassenSturz won't send it again, but it couldn't delete it from your password manager. Delete the KassenSturz entry "{entry}" there yourself (in KeePassXC, the entry with that user name). Check the PIN and type it again; after a few wrong PINs a bank blocks the login. (B-430) |
| `bank.unreachable` | | | Your bank's server couldn't be reached. Check your internet connection and the bank's address, and try again later. |
| `bank.refused` | `text?` | | Your bank refused the request. It says: {text}. Try again later; if it keeps happening, ask your bank. |
| `bank.aborted` | | | The bank's question was closed before it was answered, so nothing was done. Start again when you are ready. |
| `bank.tan-needed` | | | Your bank asks for a TAN, and KassenSturz had no way to ask you for it. Nothing was done. Try again. |
| `bank.tan-method-unsupported` | | | Your bank shows this TAN as a picture (a flicker code, photoTAN or QR code), which KassenSturz can't show yet. Choose a TAN method at your bank that sends the TAN as text or asks you to approve in its app, then try again. |
| `bank.tan-method-needed` | `offered?` | | Your bank wants an approval method chosen first. Your PIN was not called wrong. Open the advanced settings, enter one of these numbers: {offered}, and try again. |
| `bank.untrusted-server` | | | The bank server's security certificate didn't pass every check, so KassenSturz sent nothing to it. Check your internet connection and the server address; if it keeps happening, ask your bank. |
| `bank.needs-setup-dialog` | | | A chip-card login can't be set up in KassenSturz yet. Use a login with PIN and TAN for this bank, or import a file from your bank instead. |
| `bank.setup-failed` | `text?` | | The bank login couldn't be set up, so nothing of it was kept. The bank software says: {text}. Check the login name and the server address and try again. |
| `bank.folder` | | | The folder KassenSturz keeps its bank settings in couldn't be created or opened. Check that your user folder can be written to. |
| `bank.busy` | | | Another bank connection is still running. Wait for it to finish and try again. |
| `bank.keepassxc` | | | KeePassXC couldn't be reached, or it said no. Start KeePassXC, open and unlock your database, make sure Browser Integration is on, allow KassenSturz when KeePassXC asks, and try again. Until then, type the PIN each time (D-164, D-167: also when choosing KeePassXC in Settings, which then changes nothing). |
| `bank.keepassxc-answer` | | | KeePassXC answered, but KassenSturz couldn't read its answer, so nothing was saved, read or removed. Try again; if it keeps happening, report it and type the PIN each time for now (M6-B179). |
| `bank.keychain` | | | The system keychain couldn't be reached, so a saved PIN couldn't be saved, read or removed. Make sure the keychain (for example KWallet) is unlocked, or choose to type the PIN each time. |
| `bank.malformed-amount` | `amount` | | Your bank sent an amount KassenSturz can't read: {amount}. Nothing was imported. If it keeps happening, report it with the amount as shown. |
| `bank.inexact-amount` | `amount` | | Your bank sent an amount with a fraction of the smallest unit ({amount}), which KassenSturz never rounds. Nothing was imported. If it keeps happening, report it with the amount as shown. |
| `bank.amount-too-large` | `amount` | | Your bank sent an amount too large for KassenSturz to work with: {amount}. Nothing was imported. |
| `bank.missing-currency` | | | Your bank didn't say which currency the amounts are in. Nothing was imported. Check the account's currency with your bank. |
| `bank.currency-mismatch` | `expected`, `found` | | Your bank sent amounts in {found} for an account in {expected}. Nothing was imported. Check the account's currency with your bank. |
| `bank.missing-date` | | | Your bank sent a transaction without a date. Nothing was imported. If it keeps happening, report it. |
| `bank.statement` | | | The fetched transactions couldn't be used: see the cause. Nothing was imported. |

## The system keychain (`kassensturz-platform`)

The system keychain couldn't save, read or remove a secret, such as a banking PIN the user chose to save (D-057, D-147). No report carries the secret, the key or the keychain's own text (threat T-02). The front end, or `kassensturz-bank` on its behalf (`bank.keychain`), tells the user to unlock the keychain or to type the PIN each time instead.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `platform.keychain-unavailable` | | | The system keychain (KWallet or GNOME Keyring) couldn't be reached. Make sure it is running and unlocked, or choose to type the PIN each time instead. |
| `platform.keychain-failed` | | | The system keychain answered with an error, so the PIN wasn't saved, read or removed. Try again; if it keeps happening, look at the keychain in its own manager (e.g. KWalletManager), or choose to type the PIN each time instead. |
| `platform.keepassxc-unavailable` | | | KeePassXC couldn't be used to save, read or remove the PIN: it isn't running, its browser integration is off, the database stayed locked, or KassenSturz wasn't allowed in KeePassXC. Start KeePassXC, open and unlock your database, turn on Tools → Settings → Browser Integration, and try again; or type the PIN this time (D-164). |
| `platform.keepassxc-answer` | | | KeePassXC answered, but KassenSturz couldn't read the answer, so the PIN wasn't saved, read or removed. Try again; if it keeps happening, look at your KeePassXC version and report it (M6-B179). |
| `platform.keychain-not-text` | | | What the keychain holds for this login isn't a PIN that KassenSturz saved. Remove the entry in the keychain's manager and save the PIN again, or type it each time. |
| `platform.invalid-secret-key` | | | KassenSturz asked the keychain with a name it can't use. This is a bug in KassenSturz: please report it. |

## AI providers (`kassensturz-ai`)

A request to the AI provider the user set up couldn't be sent, or its answer couldn't be used (D-035, D-175, D-182, D-183). Nothing in the book changed. No report carries the provider's key, a question, an answer or the provider's own text (threats T-25, T-31); the only parameter is an HTTP status.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `ai.off` | | | AI features are switched off, so nothing was sent. Turn them on in Settings → AI features. |
| `ai.off-other-copy` | | | AI is on in this copy of KassenSturz but off in the Microsoft Store version on the same computer, which counts too (B-436), so nothing was read or sent. Switch AI on in the Store version, or remove that version (B-449). |
| `ai.no-provider` | | | No AI provider is set up yet: its address or the model is missing. Enter both in Settings → AI features. |
| `ai.bad-address` | | | This address can't be used for an AI provider. It starts with `http://` or `https://`, has the server's name, and has no login name, password, `?` or `#` part, e.g. `http://localhost:11434/v1`. |
| `ai.plain-http` | | | KassenSturz won't use this address yet: it is on another computer and starts with `http://`, so what is sent to it travels unencrypted, and anyone on the same network could read it, the questions and the provider's key included. Use the provider's `https://` address. If the provider offers only `http://` and runs in a network you trust, the user can allow unencrypted connections: on the AI settings page the message has a button "Allow unencrypted connections" that ticks the box of that name, which shows its warning, and the user then saves (D-746, D-860). An address typed without a scheme gets `http://` in front first. |
| `ai.no-consent` | | | The AI provider is on another computer, and you haven't agreed yet to what KassenSturz sends to it, or the provider or the list of what is sent changed since. Nothing was sent. Read what is sent and agree, or use a provider on this computer. In the chat, an agreement in the settings that KassenSturz can't confirm says why: the password storage can't be read now, or the agreement was kept only until KassenSturz closed (#1490). |
| `ai.settings-changed` | | | The AI provider's settings changed after this request was prepared, so it wasn't sent. Look at the request again and send it. |
| `ai.request-too-large` | | | This request is too large to send at once. Ask about less at a time. |
| `ai.key-needed` | | | The AI provider needs a key. Type it, or save it in Settings → AI features. |
| `ai.key-rejected` | | | The AI provider refused the key. Check the key in Settings → AI features, and whether it is still valid at the provider. |
| `ai.keychain` | | | The system keychain couldn't be reached, so the provider's key couldn't be saved, read or removed. Make sure the keychain (for example KWallet) is unlocked, or type the key each time. |
| `ai.keepassxc` | | | KeePassXC couldn't be reached, or it said no, so the provider's key couldn't be saved, read or removed. Start KeePassXC, open and unlock your database, make sure Browser Integration is on, and try again; or type the key each time. |
| `ai.unreachable` | | | The AI provider couldn't be reached. Check the address in Settings → AI features, that the provider is running (for a local server such as Ollama or LM Studio), and your internet connection. |
| `ai.untrusted-server` | | | The server's security certificate didn't pass the checks of this computer, so KassenSturz sent nothing to it. Check the address; a server at home needs a certificate this computer trusts. |
| `ai.timeout` | | | The AI provider took too long to answer. Try again; a local model may need a faster computer or a smaller model. |
| `ai.redirect` | | | The AI provider sent KassenSturz to another address, which KassenSturz doesn't follow. Enter the provider's final address in Settings → AI features. |
| `ai.not-found` | | | The AI provider doesn't know this address or this model. Check both in Settings → AI features. |
| `ai.missing-v1` | | | The address needs `/v1` at its end: the provider's answer to the address as typed is an error, and with `/v1` it lists its models. KassenSturz offers the address with `/v1`. |
| `ai.rate-limited` | | | The AI provider asks you to wait before the next request. Try again in a little while. |
| `ai.context-too-small` | | | The AI model's context (its working memory) is too small for this question. In the program that runs the model, load it again with a larger context length (32768 tokens or more; 65536 is better), or ask about less at a time. |
| `ai.provider-failed` | `status` | | The AI provider answered with an error (HTTP {status}). Try again; if it keeps happening, check that the program that runs the model is still running, then the provider's settings. |
| `ai.reply-too-large` | | | The AI provider's answer was too large, so KassenSturz didn't read it. Ask about less at a time. |
| `ai.bad-reply` | | | The AI provider's answer isn't what KassenSturz expects from an OpenAI-compatible provider. Check that the address points to such an interface, often ending in `/v1`. |
| `ai.plugin-failed` | | | The AI provider plugin couldn't translate the question or the answer, so nothing more was sent. Try again, or choose another kind of service in Settings › AI and ask the plugin's author. |
| `ai.plugin-missing` | | | The AI provider plugin chosen in Settings › AI was removed or can't be used any more, so nothing was sent. Choose another kind of service there, or add the plugin again. |

## The AI's read functions (`kassensturz-ai-tools`)

A model asked for something from the book that the read functions can't give (D-170, D-186). These codes go back to the model as the function's answer and show in the tool-call log (M5.4); the user sees them only there. No report repeats what the model sent, since a call is untrusted text (threat T-21): a bad argument is named by its fixed name only.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `ai-tools.unknown-function` | | | The AI asked for a function KassenSturz doesn't have, so it got nothing. Nothing to do; ask the question again in other words if the answer is missing. |
| `ai-tools.bad-argument` | `argument`, `reason?` | `arguments`, `include_closed`, `account_id`, `date`, `from`, `to`, `text`, `category_id`, `line`, `top`, `limit`, `unsorted_only`, `sort`, `min_amount`, `max_amount`, `skip_transfers`, `new_categories`, `key`, `name`, `parent_id`, `income`, `currency`, `new_rules`, `match`, `conditions`, `add_conditions`, `remove_conditions`, `check_only`, `category_name`, `parent_name`, `account_name`, `rule_name`, `parent_rule_name`, `field`, `test`, `case_sensitive`, `money_in`, `money_out`, `new_category`, `categorize`, `transaction_id`, `delete_categories`, `new_accounts`, `type`, `edit_accounts`, `account_id`, `closed`, `edit_categories`, `new_parent`, `parent_rule_id`, `new_parent_rule`, `to_top`, `edit_rules`, `rule_id`, `move_rules`, `position`, `delete_rules`, `title`, `what_happened`, `expected`, `steps`, `page`, `id`, `edit_transactions`, `new_transactions`, `delete_transactions`, `payee`, `note`, `amount`, `new_views`, `dataset`, `chart`, `grouping`, `measure`, `compare`, `period`, `new_budgets`, `edit_budgets`, `budget_id`, `category_ids`, `account_ids`, `every`, `salary_day`, `first_day`, `last_day`, `based_on`, `round_to`, `carry_over`, `data`, `show_as`, `group_by`, `categories`, `accounts`, `average`, `orientation`, `neutral`, `trend_length`, `trend_slow`, `trend_signal`, `ema_fast`, `ema_slow`, `ema_signal`, `show_accounts`, `income_categories`, `income_accounts`, `expenses_categories`, `expenses_accounts`, `formula`, `target`, `offset`, `view_id`, `edit_views`, `delete_views`, `sort_with_rules`, `join_transfers`, `other_transaction_id`, `sort_again`, `columns`, `description`, `tag_id`, `add_tag_ids`, `add_new_tags`, `new_tags`, `remove_tag_ids`, `tag_transactions`, `split_transactions`, `parts`, `reference`, `attach_bills`, `file`, `source`, `as_images`, `line-break`, `hidden-character`, `too-long`, `own-parent`, `inside-itself`, `months`, `month_starts_on`, `file_bills`, `bill_total`, `bill_currency`, `new_plans`, `edit_plans`, `plan_id`, `direction`, `amount_from_transaction_id`, `tolerance`, `unit`, `first_due`, `ends`, `paid_to`, `received_from`, `paused` | The AI asked with a value KassenSturz can't use for {argument}, such as a day that doesn't exist or too many rows, so it got nothing. Nothing to do; the AI can ask again. For a free text (`payee`, `note`, a part's `name`, a bill's `title`) {reason} says why it can't be kept: it has a line break or another control character (`line-break`), a character that hides text (`hidden-character`) or it is too long (`too-long`) (#826). For `parent_id` of `edit_categories`, {reason} is `own-parent` when the category was made its own parent and `inside-itself` when it was moved into one of its own subcategories (#860). |
| `ai-tools.unknown-field` | `argument` | `arguments`, `new_categories`, `edit_categories`, `new_rules`, `edit_rules`, `move_rules`, `delete_rules`, `conditions`, `categorize`, `delete_categories`, `new_accounts`, `edit_accounts`, `edit_transactions`, `new_transactions`, `delete_transactions`, `new_views`, `new_budgets`, `edit_budgets`, `edit_views`, `delete_views`, `sort_with_rules`, `join_transfers`, `tag_transactions`, `new_tags` | The AI prepared a change with a setting in {argument} that KassenSturz doesn't have. Nothing was prepared; the AI is told which settings {argument} takes and can ask again. |
| `ai-tools.call-too-big` | `max_bytes` | | The AI prepared a chart with a call longer than {max_bytes} bytes, far more than a chart needs. Nothing was prepared; the AI can ask again in fewer words. |
| `ai-tools.repeated-key` | | | The AI prepared a chart with the same setting written twice, so KassenSturz couldn't tell which one it meant. Nothing was prepared; the AI can ask again. |
| `ai-tools.unknown-argument` | `argument?` | `view_id`, `categories`, `accounts`, `income_categories`, `income_accounts`, `expenses_categories`, `expenses_accounts`, `formula`, `target`, `columns`, `description`, `new_views`, `edit_views`, `include_closed`, `account_id`, `date`, `from`, `to`, `text`, `category_id`, `limit`, `unsorted_only`, `sort`, `min_amount`, `max_amount`, `skip_transfers`, `account_ids`, `offset`, `group_by`, `rule_id`, `tag_id`, `reference`, `months`, `month_starts_on` | The AI prepared a change with a setting KassenSturz doesn't have, or one you haven't allowed it to send. Nothing was prepared; the AI can ask again with the settings it is offered. A setting KassenSturz knows is named in {argument}; one it doesn't know is never repeated, and the AI is told which settings it may send instead (#580). A read function refuses an argument it doesn't take the same way (#853). |
| `ai-tools.unknown-account` | | | The AI asked about an account that isn't one of yours in this book. Nothing to do; the AI can ask for the list of accounts first. |
| `ai-tools.unknown-category` | | | The AI asked about a category that isn't in this book. Nothing to do; the AI can ask for the list of categories first. |
| `ai-tools.bad-period` | `argument`, `not_before` | `to`, `from` | The AI asked about a period that ends before it starts: its {argument} is before its {not_before}. Nothing to do; the AI can ask again. |
| `ai-tools.unknown-transaction` | | | The AI prepared a change for a transaction that isn't in this book. Nothing was prepared; the AI can search for the transaction first. |
| `ai-tools.unknown-tag` | | | The AI asked about, or prepared a change with, a tag that isn't in this book. Nothing was prepared; the AI can ask for the list of tags first. It makes a new tag only in new_tags, where you allow it (D-830). |
| `ai-tools.unknown-plan` | | | The AI prepared a change to a plan that isn't in this book. Nothing was prepared; the AI can ask for the list of plans first. |
| `ai-tools.reference-too-short` | `min_chars` | | The AI searched for a bill's reference or order number with fewer than `min_chars` letters or digits, which would match far too many payments. Nothing was searched; the AI can search again with the whole reference. |
| `ai-tools.no-bill-folder` | | | The AI tried to link a bill, but no bill folder is chosen on this computer, or it is gone. Nothing was prepared; choose one under Settings › AI › Your own AI tools › Bill folder. |
| `ai-tools.bill-outside-folder` | | | The AI tried to link a file that isn't inside your bill folder. Nothing was prepared; only files in the folder you chose can be linked. |
| `ai-tools.bill-type` | | | The AI tried to read or link a file that isn't a PDF, PNG, JPEG or TIFF bill. Nothing was prepared. |
| `ai-tools.bill-not-found` | `use_instead?` | `file_bills` | The AI tried to read or link a bill that isn't in your bill folder or inbox. Nothing was prepared; the AI can look at the folder again. When a file passed to `attach_bills` is in the active receipt inbox instead of the bill folder, {use_instead} names `file_bills` (B-471, D-1010). |
| `ai-tools.bill-unreadable` | | | The bill file could not be read or decoded (it may be damaged, password-protected or not a supported PDF, PNG, JPEG or TIFF). Nothing was prepared; open the bill yourself. |
| `ai-tools.duplicate` | | | The AI tried to link a bill that this transaction already has, or the same bill twice. Nothing was prepared. |
| `ai-tools.no-inbox` | | | The AI tried to file a bill from the receipt inbox, but no inbox is chosen on this computer, or it is gone. Nothing was prepared; choose one under Settings › AI › Your own AI tools › Inbox for new bills. |
| `ai-tools.no-archive` | | | The AI tried to file a bill from the receipt inbox, but no archive is chosen on this computer. Nothing was prepared; choose one under Settings › AI › Your own AI tools › Archive for filed bills. |
| `ai-tools.bill-too-big` | `max_bytes?`, `max_set_bytes?`, `reason?`, `bills_read?` | `turn-budget` | The AI tried to read or file a bill larger than `max_bytes` bytes, or bills larger than `max_set_bytes` together, or hit the per-turn `read_bill` context budget (`reason: turn-budget`, after `bills_read` bills, D-1014). Nothing was prepared; read or file fewer bills at once, or file a large one by hand. |
| `ai-tools.bill-already-filed` | | | The AI tried to file a bill that is linked to a transaction already. Nothing was prepared. |
| `ai-tools.parts-dont-add-up` | | | The parts the AI prepared for a transaction don't add up to what the transaction did to your account (D-737). The AI is told the total, the parts' sum and the difference as exact amounts, and corrects its parts; KassenSturz never fills the gap itself. Nothing was prepared. |
| `ai-tools.too-many-changes` | | | The AI prepared more changes at once than you could review (at most 200, at most what each list allows, such as 100 edited transactions, or 3 charts). Nothing was prepared; ask for fewer at a time. |
| `ai-tools.not-allowed` | `argument` | `new_categories`, `edit_categories`, `new_rules`, `edit_rules`, `move_rules`, `delete_rules`, `categorize`, `delete_categories`, `new_accounts`, `edit_accounts`, `list_accounts`, `account_balance`, `category_totals`, `monthly_totals`, `daily_balances`, `payee_totals`, `search_transactions`, `list_categories`, `list_rules`, `page`, `edit_transactions`, `new_transactions`, `delete_transactions`, `new_views`, `new_budgets`, `edit_budgets`, `list_budgets`, `categories`, `accounts`, `propose_view`, `edit_views`, `delete_views`, `list_views`, `view_id`, `sort_with_rules`, `join_transfers`, `split_transactions`, `attach_bills`, `file_bills`, `bill_folder`, `inbox`, `read_bill`, `description`, `tag_transactions`, `new_tags`, `add_new_tags`, `list_tags`, `tag_id`, `list_plans`, `forecast`, `new_plans`, `edit_plans` | The AI tried to do something you haven't allowed it ({argument}): to read part of your book, to open a page that shows it, or to prepare a kind of change. Nothing was prepared or read. You choose what the AI may do in the AI settings, under "What the AI may do". The AI is told where the user allows it, in `setting` (D-676). |
| `ai-tools.category-in-use` | `used_by` | `subcategories`, `transactions`, `rules`, `budgets`, `schedules` | The AI wanted to delete a category that still has {used_by} in it or on it. Only an empty category can go, so nothing was prepared; move or sort what is in it first, or keep the category. |
| `ai-tools.account-not-empty` | | | The AI wanted to close an account that still holds money. Nothing was prepared; the balance has to be zero first. |
| `ai-tools.name-taken` | | | The AI prepared a new category, Rule, account or chart with a name that is already used there. Nothing was prepared; the AI can pick another name or use the one you have. |
| `ai-tools.tag-name-taken` | | | The AI prepared a new tag with the name of a tag you already have (ignoring capitals and spaces around it). Nothing was prepared; the AI is told that tag, so it can use it instead (D-830). |
| `ai-tools.not-categorizable` | | | The AI wanted to give a transaction a category, but it is a transfer between your accounts, a starting balance, or split over several categories, which only you can change. Nothing was prepared. |
| `ai-tools.transaction-locked` | `transaction_id` | | The AI wanted to change a transaction you locked (#1518, D-1018). Nothing was prepared; the AI is told which one and that you locked it on purpose, so it leaves it out and doesn't ask about it again (B-475, D-1020). You can unlock it on its page or in the list. |
| `ai-tools.not-editable` | `reason` | `split`, `transfer`, `other-currency`, `bank-delivered`, `own-date`, `own-payee`, `part-details` | The AI wanted to change the amount or the account of a transaction that has several parts, is a transfer between your accounts, is in a foreign currency or was delivered by your bank or a file, or to change a date or a payee that an account shows differently. Only you can change these. For breaking a transaction into parts (D-737, revised by D-1011): it must have exactly one part in one of your accounts, in that account's currency (else `split`, `transfer` or `other-currency`), and the parts it replaces must carry no cheque number, imported details, or (on an already-split transaction) per-part tags (`part-details`, with a model-facing hint directing the user to the Parts page); category-split `status` is ignored while the account part keeps its own status intact, and on an unsplit transaction a sole category part's tags are promoted onto the whole transaction unless they would exceed the transaction tag limit. Nothing was prepared. The AI is told why in `reason` (M6-B215). |
| `ai-tools.has-budget` | `argument`, `category_id`, `category?`, `use_instead` | `category_id`, `category_ids`, `edit_budgets` | The AI wanted a new budget for a category that already has a budget for these days and accounts, or that another new budget of the same set already covers. A category's money is in one budget at a time, so nothing was prepared; the AI can change the budget you have with {use_instead} instead, or keep only one of the new ones (M6-B216, #651). {argument} says where the AI named the category and, for `category_ids`, {category} its place in that list, counted from 1 (#628). The answer to the AI also carries the ID of that category as `category_id`, the one it has from `list_categories` (#830). |
| `ai-tools.currency-needed` | | | The AI wanted a new category at the top or a new account without saying its currency, and your open accounts use more than one currency (or there is none yet), so there is none to take by default. Nothing was prepared; the AI asks you which currency is meant and names it in `currency` (#652). |
| `ai-tools.not-cash-account` | | | The AI wanted to add a transaction to an account that is not a cash account. It may write down payments in cash only; accounts filled from your bank are not its to add to. Nothing was prepared. |
| `ai-tools.not-deletable` | | | The AI wanted to remove a transaction that is not one you entered by hand in a cash account with one category or none: a bank's or a file's transaction, a transfer or a split purchase. Only you can remove those. Nothing was prepared. |
| `ai-tools.field-locked` | `field` | `amount`, `date`, `payee`, `account`, `category`, `note` | The AI wanted to change a field of a transaction that you locked against it ({field}). Nothing was prepared. You choose which fields are locked in the AI settings, under "What the AI may do". The AI is told where, in `setting` (D-676). |
| `ai-tools.other-currency` | | | The AI wanted to book a transaction to a category in another currency. Nothing was prepared; the AI can pick a category in the transaction's currency. |
| `ai-tools.unknown-rule` | | | The AI prepared a change for, or asked to list, a Rule that isn't in this book. Nothing was prepared; the AI can list the Rules first. |
| `ai-tools.category-not-a-rule` | | | The AI sent a category's ID where a Rule's belongs, for example to `edit_rules`. Nothing was prepared; the answer says that Rule IDs come from `list_rules` (#860). |
| `ai-tools.unknown-view` | | | The AI prepared a change to a saved chart that isn't in this book, or named a dashboard instead of a chart (D-681). Nothing was prepared; the AI can list the saved charts first with `list_views`. |
| `ai-tools.name-mismatch` | `argument` | `category_id`, `parent_id`, `account_id`, `rule_id`, `parent_rule_id` | The AI named an item by its ID and also by a name, and the two don't fit ({argument}): the ID was probably copied wrongly. Nothing was prepared; the AI can copy the ID again from the list and ask again. |
| `ai-tools.nothing-to-base-on` | `reason`, `from?`, `to?` | `nothing-spent`, `book-too-short`, `spending-not-readable` | The AI asked KassenSturz to compute a budget amount from past spending, but from {from} to {to} there is nothing to base it on: nothing was spent then (`nothing-spent`), or the book doesn't reach back that far (`book-too-short`). Nothing was prepared; the AI can ask you for an amount, or count fewer periods (M6-B210). A model you don't let read categories and transactions hears only `spending-not-readable`, without the days, for either reason (M6-B222, D-704). |
| `ai-tools.not-changeable` | `argument`, `reason` | `rule_id`, `category_id`, `conditions`, `view_id`, `sort_with_rules`, `transaction_id`, `show_as`, `description`, `add_tag_ids`, `parts`, `key`; `has-sub-rules`, `is-sub-rule`, `makes-transfer`, `conditions-hidden`, `also-deleted`, `unreadable`, `nothing-to-sort`, `not-alone`, `also-changed`, `custom-kind`, `too-many-tags`, `too-many-parts`, `not-used` | The AI wanted to change a Rule in a way KassenSturz doesn't do for it: delete a Rule that has sub-Rules (`has-sub-rules`), move a sub-Rule (`is-sub-rule`), give a Rule that makes a Transfer another category (`makes-transfer`), rewrite conditions it can't see in full, such as an IBAN or a text the AI is shown cut short (`conditions-hidden`; `list_rules` marks such a Rule with `conditions_complete: false`, M6-B200), or change or move a Rule, category or saved chart that the same set deletes (`also-deleted`), or change a saved chart that this version can't read, such as one from a newer version (`unreadable`, D-681). A built-in chart is not turned into a custom one or a custom one into a built-in one, and a description is changed only on a custom chart (`custom-kind`, with `show_as` or `description`, D-729). For sorting with your Rules (`sort_with_rules`, D-682): your Rules would sort nothing right now, because every transaction a Rule fits is sorted already, was sorted or changed by you, or has to stay as it is, for example one side of a Transfer you decide first (`nothing-to-sort`); or the AI put other changes into the same set, which could make the run differ from the one you review, so it prepares them in a set of their own first (`not-alone`). For a transaction (D-693, #718): the AI named a transaction that another change of the same set also changes, removes or joins, or gave it two categories or two lists of changed fields (`also-changed`); it prepares one change per transaction, except that one `categorize` and one `edit_transactions` item may name the same transaction, as they set different fields, and both are applied together. A transaction gets at most 50 parts from the AI (`parts`, `too-many-parts`, D-737). A new tag that no transaction of the set gets is refused, so the AI can't leave unused tags behind (`key`, `not-used`, D-830). Nothing was prepared; the AI can leave the conditions out to keep them, add or remove single ones with `add_conditions` and `remove_conditions`, or you can make that change yourself. |
| `ai-tools.bad-condition` | `condition?`, `reason` | `none`, `too-many`, `shape`, `field`, `test`, `text`, `bad-pattern`, `invalid`, `not-there`, `duplicate` | A condition of a Rule the AI prepared can't be used. `condition` counts it from 1 in the Rule's list (for a condition of `add_conditions`, in that list); a Rule with no condition (`none`) or too many (`too-many`) has none. `shape` is a condition that isn't a field, a test and a text, or money in, or money out; `field` and `test` name a field or test that doesn't exist; `text` is empty, too long or holds hidden characters; `bad-pattern` is a pattern that isn't a usable pattern (no lookahead or backreferences); `invalid` is any other condition the Rule refuses; `not-there` is a place in `remove_conditions` the Rule has no condition at; `duplicate` adds a condition the Rule already has. Nothing was prepared; the AI can correct that condition and ask again. |
| `ai-tools.bad-formula` | `argument`, `position?`, `reason`, `unit?`, `most?` | `formula`, `target`, `columns`; `days`, `weeks`, `months`, `years`; `text`, `syntax`, `period-count`, `unknown-name`, `ambiguous-kind`, `ambiguous-path`, `unknown-function`, `arguments`, `kinds`, `too-big`, `target-kinds`, `invalid` | A formula the AI wrote for a number card, a progress bar or a chart's column (`columns`, D-687, whose formula must give an amount, else `kinds`) can't be used (D-650). `position` counts the character from 1. `text` is empty, too long or holds hidden characters; `syntax` isn't written the way formulas are; `period-count` has a period word whose number is outside its range, with `unit` (`days`, `weeks`, `months` or `years`) and `most`, the largest number it takes (the smallest is 1, D-740); `unknown-name` names no category of the book (a group counts as unknown, since the AI knows none); `ambiguous-kind` fits an income and a spending category, so `Income.` or `Spending.` goes in front; `ambiguous-path` fits two categories of one kind, so the path tells them apart; `unknown-function` calls no function there is; `arguments` gives a function the wrong arguments; `kinds` puts together parts that don't go together; `too-big` is over a limit of formulas; `target-kinds` is a target of another kind than the formula; `invalid` is any other mistake. Nothing was prepared; the AI can correct the formula and ask again. |
| `ai-tools.bad-description` | `argument`, `reason`, `why?`, `part?`, `layer?`, `count?` | `description`; `too-big`, `not-readable`, `hidden-character`, `not-supported`, `data-not-offered`, `not-json`, `not-an-object`, `duplicate-key`, `bad-schema`, `missing`, `wrong-type`, `bad-choice`, `unknown-dataset`, `unknown-field`, `type-mismatch`, `bad-channel-for-mark`, `layers-differ`, `bad-aggregate`, `fraction-number`, `bad-number`, `bad-date`, `bad-text`, `nothing-to-draw`; `bytes`, `depth`, `layers`, `encodings`, `filters`, `values`, `label`, `data-source`, `expression`, `transform`, `mark`, `composition`, `channel`, `horizontal`, `option`, `value`; `title`, `data`, `encoding`, `layer`, `width`, `height`, `config`, `x`, `y`, `color`, `size`, `theta`, `text`, `tooltip`, `field`, `type`, `aggregate`, `timeUnit`, `sort`, `filter`, `name` | A custom chart's description the AI wrote can't be used (D-729): `too-big` is over a limit ({why}: `bytes` is the AI's 8 KiB, the others as for `report.spec-too-big`); `not-readable` can't be read at all; `hidden-character` has a text with a control or hiding character; `not-supported` has {count} parts KassenSturz doesn't read, the first for the reason {why} (the words of the "not supported here" list, D-507), which the AI must leave out, since it can't choose to draw without them; `data-not-offered` names data the AI may not use, and `allowed` lists those it may; any other reason is the parser's word of `report.spec-invalid`. {part} names where by a word of the subset only and {layer} counts the layer from 1, never repeating the model's text. Nothing was prepared; the AI can correct the description and ask again. |
| `ai-tools.in-item` | `list`, `item` | `new_categories`, `edit_categories`, `new_rules`, `edit_rules`, `move_rules`, `delete_rules`, `categorize`, `delete_categories`, `new_accounts`, `edit_accounts`, `edit_transactions`, `new_transactions`, `delete_transactions`, `new_views`, `new_budgets`, `edit_budgets`, `edit_views`, `delete_views`, `sort_with_rules`, `join_transfers`, `new_tags`, `tag_transactions`, `split_transactions`, `attach_bills`, `file_bills`, `columns`, `new_plans`, `edit_plans` | The code behind this one is about a single item of the AI's call: the `item`th (from 1) of the list `list`, e.g. the third of `new_rules`. The AI is told the cause's own code with `list` and `item` added, so it knows which one to fix; the tool-call log shows the same. |
| `ai-tools.debug-log-off` | | | The AI wanted to read the debug log, but it is off. Nothing to do; turn on the debug log in Settings if you want the AI to look at it. |
| `ai-tools.issue-book-data` | `field` | `title`, `what_happened`, `expected`, `steps` | The AI's draft of a problem report held something from your book, such as a name, an amount or a day, so KassenSturz didn't show it. Nothing to do; the AI can write it again in general words. |
| `ai-tools.issue-secret` | `field` | `title`, `what_happened`, `expected`, `steps` | The AI's draft of a problem report held something that looks like a password or a key, so KassenSturz didn't show it. Nothing to do; the AI can write it again without it. |
| `ai-tools.book-unreadable` | | | The book couldn't be read to answer the AI. The detail says why; see that message. For your own AI tools, `kassensturz-mcp` adds the detail's `found` and `current` and, for a layout it can't read, a `next_step` keyword its instructions explain (M6-B194). |
| `ai-tools.budget-figures-unreadable` | | | The current period of one budget couldn't be counted for the AI, for the reason in the detail. The AI still sees that budget and every other one, without that budget's spent and left (M6-B198). Nothing to do; if it stays, open the budget in KassenSturz. |

## Applying changes the AI prepared (`kassensturz-ai-tools`)

The user confirmed a change set (D-199), and it couldn't be applied. Nothing of it was: the book is exactly as it was before.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `ai-changes.out-of-date` | | | A transaction in the changes was changed or removed after the AI prepared them, so nothing was changed. Ask the AI to prepare them again. |
| `ai-changes.budget-out-of-date` | | | A budget in the changes was changed or removed after the AI prepared them, or they were prepared in a period that is over now (M6-B224, #691), so nothing was changed. Ask the AI to prepare them again. |
| `ai-changes.not-allowed` | | | The changes hold a kind of change that you have turned off in the AI settings since the AI prepared them, so nothing was changed. Turn it on again in the AI settings, or ask the AI to prepare the changes again. |
| `ai-changes.not-editable` | | | The user tried to change a prepared change in a way it can't be changed (a change that can only be left out, a field it doesn't have, or one left out), so nothing was kept. Leave the change out, or take the AI's version (D-297). |
| `ai-changes.edit-text` | | | A name, title, search text, payee, note or split-part name that the user typed is invalid (empty where required, too long, or holds line breaks or hidden characters), so the edit wasn't kept. Type it again. |
| `ai-changes.edit-name-taken` | | | The name the user typed for a new category, Rule or chart is already used there, so the edit wasn't kept. Pick another name. |
| `ai-changes.edit-in-use` | | | The user left out a new category that another change of the set uses (a Rule or a transaction booked to it), so it stays. Change or leave out that change first. |
| `ai-changes.edit-refused` | | | The checks refused the user's edit, e.g. a parent of the other kind or currency, a chart kind that doesn't suit its figures, or a condition the Rule can't hold; the detail is the AI tools' code. Nothing was kept; choose something else, or take the AI's version. |
| `ai-changes.not-applied` | | | The book refused one of the changes, e.g. because a category of that name was added in the meantime, so nothing was changed. The detail says why; ask the AI to prepare them again. |
| `ai-changes.amount-too-large` | | | The book refused a change because an amount is too large (the amounts would add up to more than it can work with, or one budget's amount is above the limit), so nothing was changed. Shown instead of `ai-changes.not-applied` for these causes (B-288). Ask the AI to prepare them again with a smaller amount. |

## Your own AI tools' changes (`kassensturz-mcp`, `kassensturz-ai-tools`)

The user's own AI tool asked `kassensturz-mcp` to prepare changes (D-216, D-217). These codes go back to the AI tool as the tool's answer, never into the book; the user sees them only in that AI tool. Nothing was changed.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `mcp-writes.off` | | | Your AI tools may not prepare changes. Turn on "Let my AI tools prepare changes" in KassenSturz's AI settings if you want them to. |
| `mcp-writes.folder` | | | The folder through which changes reach KassenSturz couldn't be made or used, or this system has none yet (Linux and Windows have one; macOS not yet). Check that your user can write to KassenSturz's data folder. |
| `mcp-writes.app-not-running` | | | KassenSturz didn't take the changes within 10 seconds: it isn't open, has another book open, or AI or "Let my AI tools prepare changes" is off in it. Open the book in KassenSturz and ask your AI tool again. |
| `mcp-writes.unknown-request` | | | There are no prepared changes with that number (any more): they were decided on and already reported, or are older than an hour. Ask your AI tool to prepare them again if you still want them. |
| `mcp-writes.bad-request` | | | KassenSturz couldn't read what arrived in its folder, so it showed nothing. Ask your AI tool again; if it keeps happening, the AI tool or another program writes into the folder by itself. |
| `mcp-writes.dropped` | | | KassenSturz showed the changes but forgot them before you decided: you started a new conversation, opened another book or switched AI off. Ask your AI tool again. Closing KassenSturz doesn't forget them: the next start with the same book shows them again, for up to an hour after your AI tool sent them (B-258). |

### The receipt inbox (`kassensturz-ui-bridge`, US7, #333)

Codes the settings, the review page and the history page turn into words (`docs/RECEIPT_INBOX.md`). A bill that can't move is never lost: it stays where it was, and the message names it.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `settings.inbox-archive-nested` | | | The inbox and the archive must be two separate folders, neither inside the other, and not KassenSturz's own folder or your book's folder. Choose another folder. |
| `settings.not-written` | | | The setting couldn't be saved. Check that the settings folder can be written to, then try again. |
| `bill.move-failed` | `file`, `reason` | `changed`, `not-found`, `copy`, `verify`, `exists`, `no-space`, `no-permission`, `archive-gone`, `inbox-gone`, `no-journal`, `no-folders`, `other-inbox`, `too-long`, `outside`, `type` | A bill stayed in the inbox and wasn't linked; the other changes were made. Changed: the file changed after the AI read it, ask the AI again. Not found: it left the inbox. Exists: a file of that name appeared in the archive. No space or no permission: free up space or choose a folder you can write to. Archive or inbox gone: choose the folders again. No journal: KassenSturz couldn't note the move in its settings folder. No folders: choose an inbox and an archive. Other inbox: another inbox was chosen since. Too long: choose an archive with a shorter path. Outside: a link inside the archive would lead out of it. Verify or copy: the copy didn't match or couldn't be written and was removed; try again. |
| `bill.undo-blocked` | `files`, `reason` | the keywords of `bill.move-failed` | Nothing was undone: these bills can't be moved back into the inbox ({files}). Put them back, or choose "Undo anyway, and leave the bills where they are": the links go, the files stay in the archive. |
| `bill.redo-blocked` | `files`, `reason` | the keywords of `bill.move-failed` | Nothing was made again: these bills can't be filed again ({files}). Put them back into the inbox, then try again. |

## The AI chat (`kassensturz-ai-chat`)

A question in the chat ended without an answer (D-190, D-193). Errors of the provider keep their own `ai.` codes. The conversation is as it was before the question, and the tool-call log shows how far it got.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `ai-chat.cancelled` | | | You stopped the question, so the AI's answer, if one still comes, is not shown. A request already on its way can't be called back. Ask again when you like. |
| `ai-chat.stopped` | | | You didn't let the request go after seeing what would be sent, so nothing was sent. Ask again, and remove what you don't want to send. |
| `ai-chat.too-many-rounds` | | | The AI kept asking KassenSturz for data without answering, so KassenSturz stopped it. Ask a narrower question, or try another model. |
| `ai-chat.tool-call-as-text` | | | The AI model wrote a function call as plain text instead of making the call, so nothing was done. Ask again, or try another model; this one doesn't work well with KassenSturz's functions. |
| `ai-chat.empty-answer` | | | The AI model answered with nothing, also when asked once more. Ask again; if it keeps happening, check in the program that runs the model that its answer isn't only in its thinking, or try another model. |
| `ai-chat.too-slow` | | | The AI took too long for this question in all (twice the time one request may take), so KassenSturz stopped waiting. Ask again, perhaps about less at a time, or use a smaller or faster model. With "keep waiting" chosen for slow answers there is no such limit. |
| `ai-chat.answer-too-long` | | | The model thought or wrote for too long without finishing its answer (more than the 8192 tokens KassenSturz asks a model on this computer to stay under), so it was stopped. Ask again, perhaps about less at a time, or try another model. |
| `ai-chat.book-unreadable` | | | The book couldn't be read for the overview a model without functions gets. The detail says why; see that message. |

## The reporting layer (`kassensturz-report`)

Why a dataset for a chart or a card couldn't be made (M6a.1, D-277). No report repeats text from the book.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `report.bad-period` | | | The period ends before it starts. Choose a last day that is not before the first day. |
| `report.period-too-long` | | | The period is longer than 100 years. Choose a shorter one. |
| `report.period-not-read` | | | A chart asked for days the book was not read for, so KassenSturz did not draw it rather than show figures with transactions missing. Open the page again; if it keeps happening, tell the maintainers (this is a bug). |
| `report.document-invalid` | `reason`, `path` | `unknown-type`, `unknown-dataset`, `dataset-not-suited`, `unknown-property`, `wrong-type`, `bad-choice`, `too-long`, `bad-text`, `too-many`, `not-json`, `not-an-object`, `wrong-format`, `bad-version`, `bad-kind`, `bad-name`, `bad-id`, `duplicate-id`, `duplicate-key`, `too-deep`, `too-many-components`, `bad-frame`, `frame-outside-grid`, `frame-too-small`, `frames-overlap`, `view-needs-one-component`, `view-has-frame`, `bad-spec` (M6e.3: the `spec` of a custom chart is refused), `spec-dataset` (M6e.3: its `dataset` differs from the spec's `data.name`), `bad-origin` (M6d.6a: the `origin` of a view made from a KMyMoney report, D-450) | A component of this view or dashboard doesn't fit what KassenSturz can show, so it was not used. The path says which setting (as text from the file); correct it or create the component again in the app. |
| `report.filter-invalid` | `reason`, `dimension` | `not-an-account`, `not-a-category`, `not-a-tag`, `too-many`, `repeated`, `accounts`, `categories`, `tags` | The filter of this page or component names something it can't narrow by, so nothing was drawn with it: an account list (`dimension` is `accounts`) holds a category or the starting balances, a category list holds an account, a component's own tag list (`tags`, US5.2) holds an account, a category or a group, a list has more than 200 entries, or names one twice. Take the entry out of the filter, or choose the accounts, categories or tags again. |
| `report.document-too-big` | `max_bytes` | | This view or dashboard is bigger than {max_bytes} bytes, more than KassenSturz opens. Leave out some components. |
| `report.unsupported-document-version` | `version` | | This view or dashboard was made by a newer KassenSturz (version {version}), so this one doesn't open it. Update KassenSturz, or use a file made by this version. |
| `report.dashboard-file-invalid` | `reason`, `path` | `not-json`, `not-an-object`, `wrong-format`, `bad-version`, `unknown-property`, `duplicate-key`, `too-deep`, `bad-reference`, `unused-reference`, `too-many-references`, `path-too-long`, `id-in-file`, `bad-text`, `too-long` | This dashboard file can't be read, so nothing of it was added. The path says where in the file (as text from the file). Use a file saved by KassenSturz with *Save to a file…*, or ask the person who gave it to you to save it again. |
| `report.dashboard-file-too-big` | `max_bytes` | | This file is bigger than {max_bytes} bytes, more than a dashboard file can be, so it was not read. Check that you chose a dashboard file. |
| `report.unsupported-dashboard-file-version` | `version` | | This dashboard file was made by a newer KassenSturz (file version {version}), so this one can't read it. Update KassenSturz, or ask for a file saved by this version. |
| `report.grid-edit-refused` | `reason` | `unknown-component`, `not-editable`, `too-many-components`, `no-room`, `not-a-dashboard` | This change to the layout couldn't be made, so nothing was changed. A dashboard holds at most 100 components and reaches down at most 1,000 rows; a component of a type this KassenSturz doesn't know can be moved but not changed. Remove a component or move one up to make room, then try again. |
| `report.groups-overlap` | `category`, `first`, `second` | | {category} is in {first} and in {second}; a chart that shows parts of a whole can't count it twice. Take it out of one of them, or show them as bars or lines. |
| `report.formula-syntax` | `position`, `reason` | `empty`, `expected-value`, `missing-close`, `missing-open`, `unexpected`, `two-comparisons`, `wrong-separator`, `bad-number`, `bad-character`, `missing-quote`, `bad-period`, `unknown-kind`, `unknown-plan-figure` | This formula isn't written the way formulas are, at character {position}: a value is missing (`expected-value`, `empty`), a ) or a ( is missing, there is a part too many (`unexpected`), it compares twice, the parts of a call need ; between them, a number or a period is written wrongly, a quote isn't closed, the word before a dot is not `Income`, `Spending` or `Plans` (`unknown-kind`), the word after `Plans.` is not `OUT_DUE`, `IN_DUE`, `OUT_OVERDUE` or `IN_OVERDUE` (`unknown-plan-figure`, D-826), or it has a character formulas don't use. Change it at that place. |
| `report.formula-period-count` | `position`, `unit`, `most` | `days`, `weeks`, `months`, `years` | The number in the period at character {position} is outside its range: in "last N {unit}" (and "N months ago") N is a whole number from 1 to {most}, written without a leading zero (US5.6, D-740). Change the number. |
| `report.formula-unknown-name` | `position`, `name` | | {name} is not a category or one of My groups. Check the spelling, or put a name with spaces in single quotes: 'Eating out'. |
| `report.formula-ambiguous-name` | `position`, `name`, `paths`, `by` | `kind`, `path` | {name} fits more than one: {paths}. `by=path`: Write the one you mean with its path, as listed, or rename a group or category of the same name. `by=kind`: Write the one you mean as listed; `Income.` in front is money that came in, `Spending.` money that went out. Or rename a group or category of the same name. |
| `report.formula-unknown-function` | `position`, `name` | | There is no function called {name}. The formula field lists the functions there are. |
| `report.formula-arguments` | `position`, `function`, `reason` | `too-few`, `too-many`, `names-only`, `places` | {function} was given the wrong parts: too few, too many, something other than names of categories or groups (COUNT counts only names, not the figures of the plans, D-826), or decimal places that aren't a whole number from −9 to 10. |
| `report.formula-kinds` | `position`, `reason` | `amount-times-amount`, `number-over-amount`, `yes-no-in-arithmetic`, `yes-no-result`, `needs-yes-no`, `if-kinds-differ`, `ratio-kinds` | These parts don't go together: two amounts can't be multiplied, a number can't be divided by an amount, a yes or no can't be calculated with or be the result, IF, AND, OR and NOT need a comparison, IF's two answers must both be figures or both yes or no, and PERCENT_OF and CHANGE need two amounts or two numbers. |
| `report.formula-mixed-currencies` | `position`, `first`, `first_currency`, `second`, `second_currency` | | {first} is in {first_currency} and {second} in {second_currency}; a formula works in one currency. Leave one of them out. |
| `report.formula-no-value` | `position` | | This formula divides by zero at character {position}, so it has no value. Use IFERROR to show something else then. |
| `report.formula-too-large` | `position` | | A figure in this formula is too large, or has too many decimal places, to be worked out exactly. |
| `report.column-formula-not-amount` | `column` | | The formula of the column {column} gives a percent or a number, but a column must be an amount of money. Change the formula so that it adds or subtracts amounts, or use a card for a percent. |
| `report.formula-target` | `reason` | `kinds`, `zero`, `too-large` | The target of a progress bar does not fit its formula: it must be the same kind of figure (amounts in one currency, percents or plain numbers); a target of zero leaves nothing to measure against; or the ratio is too large to keep. Change the target. |
| `report.formula-too-big` | `limit` | `characters`, `tokens`, `depth`, `arguments`, `names`, `periods` | This formula is bigger than KassenSturz works out: at most 1,000 characters, 500 parts, 16 brackets or calls inside each other, 30 parts in a call, 64 names and 8 different periods. Make it smaller. |
| `report.spec-too-big` | `limit` | `bytes`, `depth`, `layers`, `encodings`, `filters`, `values`, `label`, `rows`, `series` | This chart description is bigger than KassenSturz reads: at most 32 KiB of text, 10 brackets inside each other, 4 layers, 8 encodings, 8 filters, 50 values in a list or 8 colors, 200 characters in a text, 10,000 rows and 50 series or slices. Make it smaller. Nothing is drawn. |
| `report.spec-invalid` | `reason`, `path` | `not-json`, `not-utf8`, `not-an-object`, `duplicate-key`, `bad-schema`, `missing`, `wrong-type`, `bad-choice`, `unknown-dataset`, `unknown-field`, `type-mismatch`, `bad-channel-for-mark`, `layers-differ`, `bad-aggregate`, `fraction-number`, `bad-number`, `bad-date`, `bad-text`, `nothing-to-draw`, `unreadable` | This chart description can't be read at {path}: the words say what is wrong there (for example a field the data doesn't have, or a number with decimals, which is written in quotes such as "12.50" so it is read exactly). Change that part. |
| `report.spec-unsupported` | `count` | | Some parts of this chart description aren't supported here ({count} of them), so the chart isn't drawn. Open the chart's properties to see which parts, and choose *Draw it without these* to draw the rest. |
| `report.book-unreadable` | | | The book couldn't be read for this chart, or a total is too large for KassenSturz to work with. The detail says why; see that message. |

### Planned for M6b (D-289 to D-295)

Not rows yet: each code gets its row in the table above (or in the store's section) in the pull request that raises it, since the test compares the table with the code. Parameters are data, shown as plain text.

- `report.document-invalid`'s reasons `frame-outside-grid`, `frame-too-small`, `frames-overlap` are rows now: the grid editor checks them (`grid::check`, M6b.1) and `Document::read` runs the same check for every dashboard (M6b.2, D-313).
- The `report.formula-` codes are rows now (M6b.6, D-317 to D-319). Every one but `report.formula-too-big` and `report.formula-target` has the position of the character it is at, counted from 1, so the formula field (M6b.7) can mark the place. `FormError.qml` has the words for all of them, and a mistake in a progress bar's target also has the parameter `target` (value `yes`), which puts "Target:" in front.
- `ai-tools.` codes for an edited change reuse the existing ones of `propose` (M6b.8); the capability check reuses the `ai.` codes of "Test connection" (M6b.9).

### Planned for M6c (D-344 to D-358)

Not rows yet: each code gets its row (in this section, the store's or the AI's) in the pull request that raises it, since the test compares the table with the code. Parameters are data, shown as plain text.

- **Budgets, in the store (M6c.L):** rows now, in the store's section above (`store.budget-unknown`, `store.budget-not-spending`, `store.budget-overlap`, `store.budget-amount`, `store.budget-period`, `store.budget-too-many`, and the keyword `budgets` of `store.category-in-use` and `ai-tools.category-in-use`). `FormError.qml` gets their words with the budget screens (M6c.5); only the keyword `budgets` of `store.category-in-use` has its words already, as deleting a category can meet it today.
- **Filters, in the report layer (M6c.6):** `report.filter-invalid` is a row now, with a second parameter `dimension` (`accounts` or `categories`) so the words can say which list; `FormError.qml` has its words since M6c.7 (D-417). A missing exchange rate (D-349), a dimension a dataset does not take and a filter that chooses nothing are **notes** in the result, not errors: the component writes their words.
- **The chart builder (M6c.8):** rows now: `ai-tools.call-too-big` (`max_bytes`), `ai-tools.repeated-key`, `ai-tools.unknown-argument` (no parameter: the model's key is never repeated; also a `propose_changes` call that still names `new_views`); `ai-tools.bad-argument` gains the keywords `data`, `show_as`, `group_by`, `categories`, `accounts` (and keeps `title`, `measure`, `compare`, `period`); `ai-tools.not-allowed` gains `categories`, `accounts` (reading them is off in the grid) and `propose_view` (Charts › Add is off). `in_currency` is not an argument yet (D-391), so it has no keyword.
- **AI-prepared budgets (M6c.11, built; D-394 to D-396):** `ai-tools.not-allowed` gains `new_budgets`, `edit_budgets` and `list_budgets`; `ai-tools.bad-argument` gains `new_budgets` and `edit_budgets` (a list whose items are not objects, or a caller that doesn't know the day), `budget_id` (not an ID, or the same budget twice), `every` (not `month`, `quarter` or `year`), `salary_day` (not a whole number from 1 to 31, or not with `every` `month`; D-651), `based_on` (not one of its words, given together with `amount`, for a budget of some days, not enough full periods in the book, or nothing spent in them; the last two are `ai-tools.nothing-to-base-on` since M6-B210), `round_to` (not 1, 5, 10, 50 or 100, or without `based_on`), `carry_over`, and `amount` (not exact decimal text, negative, or neither an amount nor `based_on` given); `category_id` was also refused for the same category twice in one set, which is `ai-tools.has-budget` since #651; the store's budget codes above (`store.budget-not-spending`, `store.budget-overlap`, `store.budget-amount`, `store.budget-unknown`, `store.budget-period`) reach the model as they reach the user, as its answer to the call; `ai-tools.too-many-changes` counts at most 50 budgets in one set.
- **Budgets over several categories (US1.10, built; D-639 to D-641):** `store.budget-choice` (row above) and the limits `categories` and `accounts` of `store.budget-too-many`; `store.budget-overlap` now also depends on the accounts. `ai-tools.bad-argument` gains `category_ids` (not a list of IDs, more than 20, or given together with `category_id`; a budget of the set already counting the same money is `ai-tools.has-budget` since #651) and `account_ids` (not a list of IDs, or more than 20); `category_id` is refused when neither is given. `store.budget-choice` reaches the model as it reaches the user; an account that isn't in the book is `ai-tools.unknown-account`. `FormError.qml` gets the words of `store.budget-choice` with the budget screens of this step.
- **Attack-test fixes (US6, B-247, B-250):** `ai-tools.too-many-changes` now also refuses a list of `propose_changes` with more items than its parameters allow (`maxItems`, e.g. 100 for `edit_transactions`), which was stated only in the schema before. `ai-tools.bad-argument` `name` and `text` now also refuse a name or a Rule condition with a word that mixes Latin, Greek and Cyrillic letters, which look alike (e.g. "Rent" with a Cyrillic "е").
- **Account filter of the totals (M6-B206, D-667):** `ai-tools.bad-argument` keyword `account_ids` now also for `category_totals` and `payee_totals` (not a list of IDs, or more than 20); an ID that is not one of the user's own accounts is `ai-tools.unknown-account`.
- **A budget's history of what it counts (US3.2, D-689, D-690):** `store.budget-period` gains `before-current-period` (a change of a budget's categories or accounts before the current period), `counts-before-start` and `counts-twice` (a file whose sets don't start with the budget or name a day twice); `store.budget-too-many` gains the limit `counts`. `FormError.qml` gets their words with the Change sheet of this step. The AI part: `edit_budgets` takes `category_ids` and `account_ids`, and `ai-tools.bad-argument` gains them for `edit_budgets` (not a list of IDs, more than 20, or the same set the budget counts now); the same store codes as for `new_budgets` reach the model (`store.budget-choice` `no-category`, `category-twice`, `account-twice`, `not-own-account` and `currencies` for a category outside the budget's currency, `store.budget-not-spending`, `store.budget-overlap`, `ai-tools.unknown-category`, `ai-tools.unknown-account`).
- **Budgets for a stretch of days (US3.11, D-688):** `new_budgets` takes `every` `range`; `ai-tools.bad-argument` gains `first_day` (missing for a range, not a `YYYY-MM-DD` day, or given for a repeating budget) and `last_day` (the same, or before today). `store.budget-period` (`ends-before-starts`, `too-long`, `carry-over-on-range`) reaches the model when the set is prepared, as it reaches the user.
- **Empty tag operation (#1469):** `ai-tools.bad-argument` with `argument: add_tag_ids` and `reason: no-tag-change` means the proposed tag change specified no tag to add or remove.
- **Shape hint of a refused change list (US3.9, D-696):** `ai-tools.bad-argument` keeps its code, parameter and keywords; when the argument was of the wrong kind, the answer to the model also has `expected_shape`, one of `a list of objects`, `an object`, `text`, `true or false` or `text that is an ID, as the read functions give it`. It is not a parameter of the report.
- **Read-tool results (US2, #593, D-670):** `ai-tools.bad-period` now names its arguments, `argument` `to` and `not_before` `from`, never the days sent (X-8); `ai-tools.bad-argument` gains `offset` (not a whole number from 0 to 100000, for `search_transactions`) and `group_by` also for `payee_totals` (not `payee` or `other_party_name`).
- **What a refused read argument takes (#1118, #1119):** `ai-tools.bad-argument` keeps its code, parameters and keywords. For a whole number out of its range (`limit`, `offset`, `top`, `months`) the answer to the model also has `min` and `max`; for `sort` it has `allowed`, the words it takes; for `min_amount` and `max_amount` it has `expected_shape` `a size as plain decimal text without a sign, e.g. 49.99`. These are not parameters of the report. `account_id` is now also a keyword for `category_totals`, `payee_totals`, `monthly_totals` and `forecast`, which take one `account_id` like `account_ids` with one ID, and refuse both at once.

### Planned for M6d (D-435 to D-447)

Not rows yet: each code gets its row in the table above in the pull request that raises it, since the test compares the table with the code. Parameters are data, shown as plain text.

- **Dashboard files (M6d.4, D-441, D-442):** rows now (`report.dashboard-file-invalid`, `report.dashboard-file-too-big`, `report.unsupported-dashboard-file-version`). The file's `dashboard` part is checked by `Document::read` and refused with its own `report.document-invalid` reasons, its path then starting with `dashboard`. Names the book lacks are **notes** on the summary page (keyword `not-found`, and `shows-more` for a list left empty), not errors.
- **The `template` key (M6d.1, D-439):** no new code; a word the program does not know is `report.document-invalid` with `bad-choice` and the path `template`.
- **Saving to a file (M6d.3, D-443):** no new code; a failed write is `export.io`.
- **KMyMoney reports (M6d.6a and M6d.6b, D-445, D-450):** no new code (the file's own errors are the importer's `import.` codes); what is not kept or kept with changes are the done page's keywords of section 5.2 of `docs/REPORT_DESIGNER_M6D.md`. A report record the reader cannot read is counted in `SkippedData::Reports`.
- **Update all (M6d.7, D-446):** no new code; the existing `bank.` codes and their words (`bank_connection::error_text`), `bank.busy` while a fetch runs.

### Planned for M6e (D-502 to D-508)

Each code gets its row in the table above in the pull request that raises it, since the test compares the table with the code. Parameters are data, shown as plain text. Design: `docs/REPORT_DESIGNER_M6E.md` section 5.

- **`report.spec-too-big`** is a row now (M6e.1, `spec::read`): `bytes`, `depth`, `layers`, `encodings`, `filters`, `values` (a `oneOf` list or the palette) and `label` are raised by the parser; `rows` and `series` are listed for the renderer (M6e.2), which raises them with the same code.
- **`report.spec-invalid`** is a row now (M6e.1, `spec::read`); `not-utf8` and `unreadable` (a file that is not an ordinary file or can't be read; the description's own `path` is empty then) are raised by the file open (M6e.3, `chart_spec::read_file`). `path` is JSON-path text from the description (`transform[1].filter.equal`; a key that is not a plain word is written in quotes, `encoding["a.b"]`). A percent field with `sum` or `mean` is `bad-aggregate`. A number with a fraction (`fraction-number`) is written in quotes instead, so it is read exactly. When parts are listed as not supported and what is left lacks something needed, `spec::read` does not refuse: the chart is empty and `Read::why_not` gives this code with `missing` (D-514).
- **`report.spec-unsupported`** is a row now (M6e.3, `count`): a stored custom chart with unsupported parts the user has not chosen to leave out; the chart's place shows it instead of drawing.
- **`report.document-invalid`** gets the keywords `bad-spec` and `spec-dataset` (M6e.3, rows now) for a custom chart whose spec is refused, or whose `dataset` differs from the spec's `data.name`.
- The **"not supported here" list** is not an error: its entries carry the words `data-source`, `expression`, `transform`, `mark`, `composition`, `channel`, `horizontal`, `option` and `value`, each with its sentence in the spec panel.

## Charts (`kassensturz-charts`)

Why a chart model couldn't be made (M6a.3, D-276).

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `charts.kind-not-supported` | `kind` | `line`, `bar`, `stacked-bar`, `area`, `pie`, `donut` | This information can't be shown as a {kind} chart. Choose another kind of chart. |
| `charts.value-too-large` | | | An amount is too large to be drawn exactly. The table below the chart still shows it. |
| `charts.amount-overflow` | | | The marks of the chart's axis are too large for KassenSturz to work with. Choose a shorter period. |

## Plugins (`kassensturz-plugin-api`)

Why a plugin file can't be added: its manifest (D-847), the permissions it asks for (D-848) or a theme's data (D-925) are refused, and nothing of the plugin is used (#791). `{key}` and `{name}` are text from the plugin file, shown as plain text.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `plugin.manifest-too-big` | `max_bytes` | | This plugin's description of itself is larger than {max_bytes} bytes, so KassenSturz doesn't read it. Ask the plugin's author for a fixed version. |
| `plugin.manifest-malformed` | | | This file isn't a KassenSturz plugin, or it is damaged. Download the plugin again. |
| `plugin.manifest-invalid` | `reason`, `key` | `missing`, `unknown-key`, `wrong-type`, `empty`, `too-long`, `too-many`, `bad-characters`, `malformed`, `duplicate` | This plugin's description of itself has a mistake in "{key}" ({reason}), so KassenSturz doesn't add it. Ask the plugin's author for a fixed version. |
| `plugin.unsupported-manifest-version` | `version` | | This plugin was made in a format this KassenSturz doesn't know (version {version}). Update KassenSturz, or look for an older version of the plugin. |
| `plugin.api-unsupported` | `major`, `minor` | | This plugin was made for a different KassenSturz (plugin API {major}.{minor}). Look for a version of the plugin made for this KassenSturz. |
| `plugin.api-too-new` | `major`, `minor` | | This plugin needs a newer KassenSturz (plugin API {major}.{minor}). Update KassenSturz, then add the plugin again. |
| `plugin.unknown-extension-point` | `name` | | This plugin wants to add something KassenSturz doesn't offer ("{name}"). Update KassenSturz, or ask the plugin's author. |
| `plugin.unknown-permission` | `name` | | This plugin asks for a permission KassenSturz doesn't know ("{name}"). Update KassenSturz, or ask the plugin's author. |
| `plugin.permission-not-allowed` | `permission` | `read_book`, `propose_changes`, `network` | This plugin asks for more than its kind of plugin may have ({permission}), so KassenSturz doesn't add it. Ask the plugin's author. |
| `plugin.data-only-mixed` | | | A plugin that changes the app's look or layout can't also run code, so KassenSturz doesn't add this one. Ask the plugin's author. |
| `plugin.file-too-big` | `max_bytes` | | This plugin file is larger than {max_bytes} bytes, so KassenSturz doesn't read it. Check that you picked a plugin file. |
| `plugin.not-a-plugin` | | | This file isn't a KassenSturz plugin, or it is cut off or damaged. Download the plugin again. |
| `plugin.manifest-missing` | | | This file is a WebAssembly module but not a KassenSturz plugin: it doesn't describe itself. Ask the plugin's author. |
| `plugin.manifest-twice` | | | This plugin describes itself twice, so KassenSturz can't tell which description is true and doesn't add it. Ask the plugin's author. |
| `plugin.unknown-section` | `name` | | This plugin holds a part this KassenSturz doesn't know ("{name}"). Update KassenSturz, or ask the plugin's author. |
| `plugin.data-only-has-code` | | | A plugin that changes the app's look or layout may not contain code, and this one does, so KassenSturz doesn't add it. Ask the plugin's author. |
| `plugin.theme-missing` |  |  | This theme plugin holds no colors, so KassenSturz doesn't add it. Ask the plugin's author for a fixed version. |
| `plugin.theme-twice` |  |  | This theme plugin holds its colors twice, so KassenSturz can't tell which are meant and doesn't add it. Ask the plugin's author. |
| `plugin.theme-unexpected` |  |  | This plugin holds colors for the app but doesn't say it is a theme, so KassenSturz doesn't add it. Ask the plugin's author. |
| `plugin.theme-too-big` | `max_bytes` |  | This theme's colors take more than {max_bytes} bytes, so KassenSturz doesn't read them. Ask the plugin's author for a fixed version. |
| `plugin.theme-malformed` |  |  | This theme's colors can't be read, so KassenSturz doesn't add it. Ask the plugin's author for a fixed version. |
| `plugin.unsupported-theme-version` | `version` |  | This theme was made in a format this KassenSturz doesn't know (version {version}). Update KassenSturz, or look for an older version of the theme. |
| `plugin.theme-invalid` | `reason`, `key` | `missing`, `unknown-key`, `wrong-type`, `empty`, `too-long`, `bad-characters`, `malformed`, `wrong-way`, `out-of-range` | This theme has a mistake in "{key}", so KassenSturz doesn't add it. Ask the plugin's author for a fixed version. |
| `plugin.theme-low-contrast` | `key` |  | With this theme, some text would be hard to read ("{key}" doesn't stand out enough from the background), so KassenSturz doesn't add it. Ask the plugin's author for a version with stronger colors. |
| `plugin.density-missing` |  |  | This layout plugin holds no layout, so KassenSturz doesn't add it. Ask the plugin's author for a fixed version. |
| `plugin.density-twice` |  |  | This layout plugin holds its layout twice, so KassenSturz can't tell which is meant and doesn't add it. Ask the plugin's author. |
| `plugin.density-unexpected` |  |  | This plugin holds a layout for the app but doesn't say it is a layout plugin, so KassenSturz doesn't add it. Ask the plugin's author. |
| `plugin.density-too-big` | `max_bytes` |  | This layout plugin's layout takes more than {max_bytes} bytes, so KassenSturz doesn't read it. Ask the plugin's author for a fixed version. |
| `plugin.density-malformed` |  |  | This layout plugin's layout can't be read, so KassenSturz doesn't add it. Ask the plugin's author for a fixed version. |
| `plugin.unsupported-density-version` | `version` |  | This layout plugin was made in a format this KassenSturz doesn't know (version {version}). Update KassenSturz, or look for an older version of the plugin. |
| `plugin.density-invalid` | `reason`, `key` | `missing`, `unknown-key`, `wrong-type` | This layout plugin has a mistake in "{key}", so KassenSturz doesn't add it. Ask the plugin's author for a fixed version. |

## Running plugins (`kassensturz-plugin-host`)

Why a plugin couldn't be loaded or stopped while it ran (D-850). A refused plugin file reports its `plugin.*` code instead. A plugin importer or exporter that fails reports these codes too, not an `import.` or `export.` one, since the plugin, not the file, is at fault (D-852); a plugin importer that refuses a file says so with `import.malformed`, and a statement in a currency that isn't current gives `import.unknown-currency`. `{module}` and `{name}` are text from the plugin file, shown as plain text. After `plugin-host.ran-too-long`, `plugin-host.trapped` or `plugin-host.input-not-accepted` the plugin takes no more calls until it is loaded again.

| Code | Parameters | Keywords | What happened, and what the user can do |
|---|---|---|---|
| `plugin-host.ai-off` | | | This kind of plugin is switched off in Settings, so KassenSturz doesn't use it. (The message doesn't name AI: nothing does while AI is off, D-013.) |
| `plugin-host.module-invalid` | | | This plugin's code is damaged or uses something KassenSturz doesn't run. Download the plugin again, or ask its author. |
| `plugin-host.import-not-allowed` | `module`, `name` | | This plugin wants to reach something KassenSturz doesn't give plugins ("{module}" "{name}"), so it isn't started. Ask the plugin's author. |
| `plugin-host.start-failed` | | | This plugin failed while starting, or asked for more memory than KassenSturz gives a plugin. Ask the plugin's author. |
| `plugin-host.export-missing` | `name` | | This plugin lacks a part KassenSturz needs ("{name}"). Ask the plugin's author. |
| `plugin-host.export-wrong-type` | `name` | | A part of this plugin doesn't fit what KassenSturz expects ("{name}"). Ask the plugin's author. |
| `plugin-host.no-code` | | | This plugin only changes the app's look or layout and can't do this. |
| `plugin-host.input-too-big` | `max_bytes` | | This is more than {max_bytes} bytes, more than KassenSturz hands a plugin. Try a smaller file or a shorter period. |
| `plugin-host.input-not-accepted` | | | The plugin gave KassenSturz no room for its input, so it was stopped. Load it again, or ask the plugin's author. |
| `plugin-host.output-too-big` | `max_bytes` | | The plugin's answer is larger than {max_bytes} bytes, so KassenSturz didn't take it. Nothing was changed. Ask the plugin's author. |
| `plugin-host.output-invalid` | | | The plugin's answer was damaged, so KassenSturz didn't take it. Nothing was changed. Ask the plugin's author. |
| `plugin-host.permission-missing` | `permission` | `read_book`, `propose_changes` | This plugin didn't ask for the permission it needs for this, so KassenSturz doesn't run it. Ask the plugin's author for a fixed version. |
| `plugin-host.ran-too-long` | | | The plugin worked too long and was stopped. Nothing was changed. Try a smaller file or a shorter period, or ask the plugin's author. |
| `plugin-host.trapped` | | | The plugin failed and was stopped. Nothing was changed. Ask the plugin's author. |
| `plugin-host.stopped` | | | The plugin was stopped earlier. Load it again to use it. |
