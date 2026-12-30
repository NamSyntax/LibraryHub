# Verifying a Linux build

The development checks use Rust 1.101.0, a C build toolchain, Make, Node.js 24, npm and Playwright. Run them from the repository root. Install the browser system libraries for your distribution first.

```sh
npm ci
npx playwright install --only-shell chromium firefox webkit
make check browsers package
(cd dist && sha256sum --check *.sha256)
```

`make check` runs Rustfmt, Clippy with warnings denied, Rust integration tests, Biome, the debug build and Node tests with Chromium. `make browsers` uses the release executable for all three engines. `make package` builds an archive for the host architecture including notices, the guide and a sample CSV. CI retains the package for review. There is no automatic public release.

## What the tests prove

| Area | Exercise |
| --- | --- |
| [Storage and API](../tests/backend.rs) | Ten tests launch real binaries, including two processes on one file. They check stale writes, rollback, reissued copies, date boundaries, 50-copy batches, imports, origin checks, file permissions, backup and recovery. |
| [Catalog](../tests/catalog.mjs) | Four checks cover Unicode search, calendar arithmetic, reader and copy identity, and available copies beyond the first eight title matches. |
| [Browser](../tests/browser.mjs) | Six workflows per engine cover first use, editing, validation, mixed returns, printing, keyboard lookup, renewal, conflicting tabs and filtered labels. The Chromium run includes axe scans for the main views and help. |

These suites passed locally on Chromium, Firefox and WebKit. Layout checks use widths of 320, 390, 800 and 1,360 CSS pixels. Automated scans leave manual work, particularly screen-reader behavior and actual print dimensions. WebKit used separate compatible user-space libraries on this Linux host.

## Check a label sheet

After building the debug executable and installing Chromium, save the sample labels as a PDF.

```sh
LABEL_PDF=/tmp/loanleaf-labels.pdf node --test --test-name-pattern='Print labels' tests/browser.mjs
```

For the local check, each A4 page was rasterized at 200 dpi with pdftoppm and decoded with ZXing-C++ 3.2.3. The two pages yielded all 16 sample codes, B101 through B116, once each. A physical printer and scanner were not tested.

## Measure the catalog

```sh
cargo test --release --locked --test backend measure_catalog -- --ignored --nocapture
```

The benchmark starts 11 fresh databases in the system temporary directory. For each, it posts a synthetic 1,000-copy CSV to the running server, then reads the first populated snapshot. It measures loopback HTTP time, including server-side validation, SQLite and response transfer. It excludes process startup, client-side JSON decoding and browser rendering. There is no pass threshold.

One run on Nobara 44 x86-64, AMD Ryzen 9 8945HX, Rust 1.101.0 gave median times of **3.54 ms for import** and **0.93 ms for the snapshot**. The release executable was 4,753,928 bytes. The temporary filesystem, cache state and workload affect these numbers. Repeat with representative title lengths and your own storage before sizing a collection.
