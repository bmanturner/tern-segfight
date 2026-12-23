#!/bin/sh
# Every check that needs neither pMARS nor the network.
set -eu
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
if command -v luau >/dev/null; then
	(cd plugin && luau test/run.luau)
else
	echo "luau is not installed; the plugin's own tests were skipped" >&2
fi
