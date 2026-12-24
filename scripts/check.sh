#!/bin/sh
# Every check that needs neither pMARS nor the network.
set -eu
cd "$(dirname "$0")/.."
# The live server has run the migrations that are on main. GitHub's checkout has no history, so there
# the workflow says what main was before.
base=${MAIN_BEFORE:-$(git merge-base HEAD origin/main 2>/dev/null || true)}
if [ -n "$base" ]; then
	git cat-file -e "$base" 2>/dev/null || git fetch --quiet --depth=1 origin "$base"
	changed=$(git diff --name-only --no-renames --diff-filter=MDT "$base" -- crates/server/migrations)
	if [ -n "$changed" ]; then
		echo "Undo your change to $changed and add another migration: the live server will not run this one again." >&2
		exit 1
	fi
fi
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
