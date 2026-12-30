# Loanleaf

**Three readers drop off a stack of books. Which ones go back on the shelf, and which are still on loan?**

Scan the books in any order. Loanleaf checks in just those copies and prints a slip sorted by shelf. The slip leaves out reader names and card numbers.

![The circulation desk with three books from different readers ready for check-in, alongside upcoming due dates](docs/desk.png)

Loanleaf is a circulation desk for a classroom, reading room or community library with one staff computer. The Linux executable contains the browser interface and SQLite. You can run a shift without an internet connection.

## Try a return

From an extracted Linux package, run `./loanleaf demo`. To build from source, install [rustup](https://rustup.rs/), a C toolchain and Make. Run these commands from the repository root. The first build downloads dependencies.

```sh
rustup toolchain install --no-self-update
make demo
```

Open the full private link printed in your terminal. Keep the process running.

1. Choose **Check in**. Type `B108`, `B110` and `B104`, pressing Enter after each. The stack should match the screenshot.
2. Choose **Check in · 3**. The slip lists Essays, Fiction and Nature. Print it or close it and choose **Last slip**.
3. Open **Loans** and search for `R02`. Linh returned *Invisible Cities* but still has *A Wizard of Earthsea*.
4. Open **Review** to extend that loan. To lend *Invisible Cities* again, choose **Desk → Check out**, enter `R01`, then `B110`, and confirm the due date.

Press Ctrl+C in the terminal to discard the demo. It runs entirely in memory.

## Start your own library

```sh
make build
./target/release/loanleaf
```

The packaged equivalent is `./loanleaf`. Open the new link. The database starts empty and stays on this computer.

| At the desk | Where to go |
| --- | --- |
| Add books | **Catalog → Add copy** or **Import CSV**. Give each physical copy a unique code. |
| Make labels | Filter **Catalog** or **Readers**, then choose **Print labels**. Test a label with your scanner before printing a batch. |
| Make a card | **Readers → New reader**. A display name and card number are enough. |
| Work without a mouse | Press `/` to search, ↑ or ↓ to choose, Enter to add, Tab to reach the action and Esc to close a dialog. |
| Find overdue books | Open **Loans** and select **Overdue**. A book due today is still on time. |

**Protect the library file.** Run `./target/release/loanleaf backup desk-copy.sqlite3` with a new filename. Keep a verified copy on another device. The [operator guide](docs/guide.md) covers imports, recovery, deployment and who can see reader data.

## How a return works

![A stack goes from the browser to Rust and SQLite. All selected loans close in one transaction or the stack is rejected for review.](docs/architecture.svg)

[Editable Excalidraw source](docs/architecture.excalidraw) · [Product research and architecture](docs/design.md) · [Verification and benchmarks](docs/verification.md)

A copy is available when it has no open loan. The [schema](src/schema.sql) enforces that rule. The [transaction handler](src/store.rs) checks the revision the operator reviewed. If another window saved first, reload the desk, review the remaining scans and confirm again.

## Development

```sh
npm ci
npx playwright install --only-shell chromium
make check
make package
```

The checks require Node.js 24 and npm. Packaging uses Bash, Python 3, GNU tar and SHA-256 utilities. Find the host-specific archive and checksum in `dist/`. The [Linux workflow](.github/workflows/ci.yml) also exercises Firefox and WebKit.

## Project history

I built [LibraryHub](https://github.com/NamSyntax/LibraryHub/tree/49ec0e45faf5854dfda762ce008988e7f7a731e6) for an undergraduate Database Design project in 2023. The original Windows Forms application used SQL Server. Loanleaf keeps the circulation problem and replaces the stock counters with a record for every physical copy. The original submission remains in Git.

**Author** [NamSyntax](https://github.com/NamSyntax) · [namsyntax@gmail.com](mailto:namsyntax@gmail.com) · **Student ID** `20H1120232`
