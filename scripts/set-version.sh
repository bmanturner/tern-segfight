#!/bin/bash
# Writes a version into every place that has one: set-version.sh 0.3.1
# Only release.sh and the release workflow call it, since installed copies act on that number.
set -euo pipefail
cd "$(dirname "$0")/.."
new=${1:?which version, such as 0.3.1?}
[[ $new =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "A version is three numbers." >&2; exit 1; }
sed -i.old "s/^version = \".*\"/version = \"$new\"/" plugin/plugin.toml Cargo.toml
rm plugin/plugin.toml.old Cargo.toml.old
cargo update --workspace --quiet
