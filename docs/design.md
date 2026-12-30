# A circulation desk for one computer

## Starting point

The [2023 implementation](https://github.com/NamSyntax/LibraryHub/blob/49ec0e45faf5854dfda762ce008988e7f7a731e6/LibraryHub/LibraryHub/MyClasses/Borrowings_proc.cs) used a SQL transaction around a loan and its line items. That boundary was worth keeping. The return path applied a status to the entire slip and changed stock counters for every line. It could not represent a reader bringing back just one of two books. Updating an already closed slip could apply the counters again. The checkout path also refused readers who had any outstanding loan.

The original solution contains operator and reader forms, password handling, wish lists, and SQL Server data and log files. Its database directory is named for MySQL. The C# client actually uses SqlClient. A Linux build of the solution failed at MSB3644 because .NET Framework 4.8 reference assemblies were missing. I did not attach the archived database or test with its personal records.

## Evidence and choices

[Harford County's library routines](https://www.hcps.org/departments/docs/curriculum/librarymedia/elementaryschool.pdf#page=66) describe students bringing a card and a stack of books with visible barcodes. [Libib's circulation guide](https://support.libib.com/libib/website/lending.html) describes copy-specific codes and a checkout queue. Those are reasons to support keyboard scanners, name lookup and batching. They do not establish how often small libraries need mixed returns. A shelf-ordered handoff is the hypothesis to test with operators.

| Direction | Who benefits | Cost and decision |
| --- | --- | --- |
| A hosted library catalog | Readers looking up books from home. [TinyCat](https://blog.librarything.com/2026/04/happy-10th-birthday-tinycat/) already serves small collections with discovery and circulation. | Public search would require a deployment, access rules and a plan for account support. Choose an existing system if discovery is the priority. |
| A single offline desk | Volunteers who lend a few shelves from one computer. [Koha](https://koha-community.org/manual/23.05/en/html/circulation.html) documents a separate offline workflow with later synchronization. | One local database avoids a sync queue. The trade is no second site, public catalog or simultaneous branch management. This is the chosen scope. |
| An unattended return station | A busy room where visitors could scan books themselves and leave them in bins. | This would need a public interface that never exposes current borrowers, a way to dispute scans and a physical handoff check. A wrong scan could release a book still in someone's bag. Keep the operator in the loop. |

The real test is whether staff can go from a mixed stack to a sorted cart without opening three reader profiles. Ask a first-time operator to return two of one reader's three books and one other reader's book. Verify the remaining loan, check the shelf sequence and count corrections. No field study has been conducted.

## Boundaries

- [main.rs](../src/main.rs) resolves the data file and separates demo, verification, backup and normal startup. [server.rs](../src/server.rs) binds IPv4 loopback, serves compiled-in assets, validates the launch key, checks Host and Origin and limits bodies to 2 MiB. The browser sends credentials in an authorization header. The key comes from the link fragment and lives in session storage. See [OWASP's guidance on custom headers and origin checks](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html).
- [store.rs](../src/store.rs) owns validation, parameterized statements, backups and transactions. Each process has one connection behind a mutex. Blocking database work runs outside the async event loop. [BEGIN IMMEDIATE](https://sqlite.org/lang_transaction.html) acquires the write transaction before the revision check, even across processes. A successful operation replaces the revision. An error rolls the transaction back. A second writer waits up to three seconds for the database lock.
- The [schema](../src/schema.sql) uses separate namespaces for reader cards and copy codes. A [unique partial index](https://www.sqlite.org/partialindex.html) covers loans without a closing date. A return names loan IDs, so a stale return cannot close a later checkout of the same copy. Removing an inactive record clears its foreign key in closed loans. The desk displays open loans and the 50 most recent returns that still have both records.
- [api.js](../web/api.js) handles authenticated requests. [catalog.js](../web/catalog.js) creates lookup maps and sorts by due date. [app.js](../web/app.js) holds pending scans in memory. The server returns a consistent snapshot on each refresh. The model favors simplicity and small collections. If catalog size starts dominating response time, measure before moving filtering and paging into SQL.
- The service bundles SQLite and plain browser assets in one Rust binary. There is no runtime package manager, remote font, browser database or production JS toolchain. The browser supplies accessibility primitives, responsive layout and print preview. Linux is the supported target. The database format is versioned and unknown versions are refused.

## Delivery milestones

| Milestone | Acceptance exercise |
| --- | --- |
| Replace the desktop dependency | Start the in-memory desk on Linux, scan a card and check out two copies with one date. |
| Resolve returns by copy | Return a mixed stack, verify the remaining loan and inspect the reader-free print view. Race two processes and require one successful write. |
| Support a real shift | Load a spreadsheet, print codes, restart the desk, restore a verified snapshot in another folder and launch the packaged executable. |

For a longer shift, the next useful evidence would come from a physical label printer and volunteer staff using their own scanner. Remote accounts, fees, holds, background mail and a wish list remain outside this desk's scope.
