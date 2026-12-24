#!/bin/bash
# Publishes a version: release.sh 0.3.0 [--rehearse]
# The release workflow runs it on GitHub, with Linux helpers built before in $LINUX_HELPERS.
# Installed copies look for a new version on main and install it by themselves, so this is the only
# way a version may change. It needs macOS with Tern, Docker for the Linux helpers, and luau.
set -euo pipefail
cd "$(dirname "$0")/.."
new=${1:?which version, such as 0.3.0?}
stop() { echo "$1" >&2; exit 1; }

[[ $new =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || stop "A version is three numbers."
old=$(sed -n 's/^version = "\(.*\)"/\1/p' plugin/plugin.toml)
[ "$old" != "$new" ] && [ "$(printf '%s\n%s\n' "$old" "$new" | sort -V | tail -1)" = "$new" ] || stop "$new does not come after $old."
[ "$(git branch --show-current)" = main ] || stop "Not on main."
[ -z "$(git status --porcelain)" ] || stop "There are uncommitted changes."
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || stop "main is not what GitHub has."
grep -q "^## $new\$" CHANGELOG.md || [ "${2:-}" = --rehearse ] || stop "CHANGELOG.md says nothing about $new."
command -v luau >/dev/null || stop "luau is missing."

trap 'git checkout -q -- . && echo "Nothing was published." >&2' ERR
./scripts/set-version.sh "$new"
if [ -n "${LINUX_HELPERS:-}" ]; then
	./scripts/build-helper.sh --mac
	install -m 755 "$LINUX_HELPERS"/segfight-Linux-aarch64 "$LINUX_HELPERS"/segfight-Linux-x86_64 plugin/bin/
else
	./scripts/build-helper.sh --all
fi
./scripts/check.sh
./scripts/try-plugin.sh
if [ "${2:-}" = --rehearse ]; then
	git diff --stat
	git checkout -q -- .
	echo "All of it works. Nothing was published."
	exit 0
fi
git commit -qam "Release $new"
trap - ERR
git tag "v$new"
git push --atomic origin main "v$new"
echo "Published $new. Copies in use install it within about six hours, at a quiet moment."
