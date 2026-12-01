check: code-check
	dprint check
	cargo audit --file Cargo.lock

code-check:
	cargo fmt --all -- --check
	cargo clippy --workspace --locked --all-targets -- -D warnings
	cargo check --workspace --locked --all-targets
	cargo test --workspace --locked
	python3 -m unittest discover -s tools -p 'test_*.py'

build:
	cargo build --workspace --release --locked
