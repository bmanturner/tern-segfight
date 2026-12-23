#!/bin/sh
# Writes plugin/THIRD-PARTY-NOTICES.txt. Needs cargo-about (cargo install cargo-about).
set -eu
cd "$(dirname "$0")/.."
PATH="$PWD/target/tools/bin:$PATH"
out=plugin/THIRD-PARTY-NOTICES.txt
cargo about generate --config about.toml --manifest-path crates/helper/Cargo.toml scripts/notices.hbs > "$out.new"
{
	cat "$out.new"
	printf '\n------------------------------------------------------------------------\n'
	printf 'The typeface Anybody, in the pane and in the pictures of matches:\n\n'
	cat crates/helper/fonts/OFL.txt
} > "$out"
rm "$out.new"
