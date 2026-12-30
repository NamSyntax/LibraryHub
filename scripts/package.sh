#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked
host=$(rustc -vV | sed -n 's/^host: //p')
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/loanleaf"
mkdir -p "$root" dist
cp target/release/loanleaf README.md "$root/"
cp -r docs "$root/"
cp src/demo.csv "$root/example.csv"
cargo metadata --locked --format-version=1 --filter-platform "$host" |
python3 -c '
import json, sys
from pathlib import Path
for crate in json.load(sys.stdin)["packages"]:
    if not crate["source"]:
        continue
    path = Path(crate["manifest_path"]).parent
    files = sorted(path.glob("LICENSE*"))
    if not files:
        sys.exit("Check license for " + crate["name"])
    for file in files:
        print(crate["name"], crate["version"], file.name)
        print(file.read_text())
' > "$root/THIRD-PARTY.txt"
cat > "$root/START.txt" <<'START'
Run ./loanleaf demo in this directory and open the private link in your browser.
Press Ctrl+C to discard the demo. Run ./loanleaf to start a persistent desk.
See docs/guide.md for data location, scanner setup and recovery.
START
archive="loanleaf-$host.tar.gz"
tar -czf "dist/$archive" -C "$work" loanleaf
cd dist
sha256sum "$archive" > "$archive.sha256"
sha256sum --check "$archive.sha256"
