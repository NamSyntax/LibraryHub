# Operating Loanleaf

## Deploy on a staff workstation

Use a trusted Linux account, local storage and a modern browser. For a Linux archive from a compatible machine, run the following in the directory containing the archive and checksum.

```sh
sha256sum --check loanleaf-*.tar.gz.sha256
tar -xzf loanleaf-*.tar.gz
cd loanleaf
./loanleaf demo
```

The executable needs a compatible glibc and libgcc. If it does not start, build from source on the target machine. No system service is needed. Stop the demo with Ctrl+C and start `./loanleaf` for a real library.

Use the complete link from the current terminal. The default address is on 127.0.0.1 port 4351. Use `./loanleaf --port 0` to choose a free port. A new launch generates a new private link. Anyone with local access and the link can read and change the library. Avoid sharing the terminal, browser session or printed launch link. Stop the process and lock the workstation between shifts. Do not expose the service through a reverse proxy.

The default file is `$XDG_DATA_HOME/loanleaf/desk.sqlite3` or `~/.local/share/loanleaf/desk.sqlite3`. Override it with `--db PATH` on every command. A missing file starts a new library when serving. Check the displayed path if the catalog looks empty. New files use mode 0600. Data and backups are unencrypted. Use protected storage and keep personal data to a minimum. A reader alias and a unique card work well.

## Bring a collection

**Catalog → Import CSV** expects UTF-8, at most 1 MiB and up to 1,000 copies per file. Keep the four column names in order.

```csv
code,title,author,shelf
A001,"The Wind in the Willows",Kenneth Grahame,Junior 02
A002,"The Wind in the Willows",Kenneth Grahame,Junior 02
B001,"Field notes, volume 2",,Reference 04
```

Give every actual copy a separate label. Use 1–32 ASCII letters or digits with optional dots, hyphens and underscores after the first character. Codes are stored in uppercase. Keep leading zeroes by formatting the column as text in a spreadsheet. Reader cards use the same rules and have a separate namespace. Title and shelf are required. Author can be blank.

Check the preview and count before committing. A duplicate code inside the file or in the library blocks the batch. Correct the spreadsheet and select the file again. Catalog edits keep existing loan references. To retire a record, check its copies in first. Removing a reader or copy is permanent and unlinks closed loans, including those in the recent-returns list. Existing backups may still contain the original data.

**LibraryHub migration.** Keep the old SQL Server files and application separate. From a working legacy installation, export the catalog to a spreadsheet, then map physical copies by inventory and assign shelf codes. Keep the old book identifier in a separate crosswalk if it described a quantity. Reconcile open loans manually against the original slips before switching desks. Loanleaf cannot infer individual copy identities from inventory counts. There is no automatic MDF, account, password or loan-history import.

## Print and scan

Filter **Catalog** or **Readers** first. **Print labels** shows the current page, up to 24 codes. Print at actual size. Turn off browser headers and footers. Check contrast, margins and a test scan before printing more. Prefer short codes on small labels. Reader labels omit names. Filter to one exact match to replace a damaged label.

Use a Code 128 scanner in keyboard mode with Enter after each scan. Check the keyboard layout if punctuation looks wrong. Press `/` to focus the search field. Type the code and press Enter for the same result. Names and titles support accent-insensitive searches. On multiple matches, choose with the arrow keys before pressing Enter.

- **Check out** uses one reader, up to 50 copies and a shared due date. The default is 14 days. You can choose today through 366 days ahead. A reader may borrow more while other loans are open.
- **Check in** accepts up to 50 active loans across readers. Remove an accidental scan with × before confirming. **Last slip** reopens the most recent successful check-in slip in this tab until a page refresh. A completed return cannot be undone. Check the copy out again to correct an error.
- **Loans → Review** extends a loan to a later date or adds it to the return stack. The workstation's local calendar determines due status. Refresh the desk at the beginning of each shift and after midnight.

Switching views keeps both stacks in memory. If another tab saves first, **Reload** on the error message fetches current records and removes unavailable scans. Recheck the name, codes and due date. A browser refresh clears all unsaved scans. If the connection drops during a write, inspect **Loans** and **Recent returns** before repeating it.

## Back up and recover

Use the same database path you launched. The SQLite backup API captures a consistent file during operation. The command verifies the result and refuses to overwrite an existing path.

```sh
./loanleaf check
./loanleaf backup desk-copy.sqlite3
./loanleaf --db desk-copy.sqlite3 check
```

Store a dated copy on a separate protected device. To restore, stop the desk and keep the original file and any journal files together. Work in a fresh directory and leave your backup untouched.

```sh
mkdir -m 700 recovery
install -m 600 desk-copy.sqlite3 recovery/desk.sqlite3
./loanleaf --db recovery/desk.sqlite3 check
./loanleaf --db recovery/desk.sqlite3
```

Check the most recent loans and confirm the expected count before resuming. Use the recovered path on subsequent launches. Reconcile any lending after the backup time from your own records. If a disk fills up, free space and verify the database before retrying. Never replace a file under a running desk.
