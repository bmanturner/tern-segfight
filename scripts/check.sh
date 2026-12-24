#!/bin/sh
# Every check that needs neither pMARS nor the network.
set -eu
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
if command -v luau >/dev/null; then
	(cd plugin && luau test/run.luau)
elif [ -n "${CI:-}" ] && [ "$(uname -s)-$(uname -m)" != Linux-aarch64 ]; then
	echo "luau is missing, so the plugin's own tests cannot run." >&2
	exit 1
else
	echo "luau is not installed; the plugin's own tests were skipped" >&2
fi
