.PHONY: demo build check browsers package

demo:
	cargo run --locked -- demo

build:
	cargo build --locked --release

check:
	cargo fmt --all --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked
	npm run check
	cargo build --locked
	npm test

browsers: build
	BINARY=./target/release/loanleaf BROWSER=chromium npm test
	BINARY=./target/release/loanleaf BROWSER=firefox npm test
	BINARY=./target/release/loanleaf BROWSER=webkit npm test

package:
	./scripts/package.sh
