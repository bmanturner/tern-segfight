#!/bin/bash
# Loads the plugin into a Tern of its own, without a window, and looks at its menu:
#   try-plugin.sh [DIR]
set -euo pipefail
cd "$(dirname "$0")/.."
PLUGIN=$(cd "${1:-plugin}" && pwd)
TERN=$(command -v tern || echo /Applications/Tern.app/Contents/MacOS/tern)
# Short, since a socket's path may not be long.
T=$(mktemp -d /tmp/sf.XXXXXX)
mkdir "$T/home"
# A clean environment: the Tern somebody works in must not notice any of this.
own() { env -i PATH="/usr/bin:/bin:/usr/sbin:/sbin" HOME="$T/home" TMPDIR="$T" SHELL=/bin/bash LANG=en_US.UTF-8 TERN_DAEMON_SOCKET="$T/d" "$TERN" "$@"; }
ctl() { own ctl --control "$T/c" "$@"; }
trap 'ctl quit >/dev/null 2>&1 || true; sleep 0.5; rm -rf "$T"' EXIT
own serve --control "$T/c" --out "$T/out" >"$T/log" 2>&1 &
for _ in $(seq 100); do [ -S "$T/c" ] && break; sleep 0.1; done
ctl size 1000 800 1 >/dev/null
ctl plugins load "$PLUGIN" >/dev/null
ctl palette "New Segfight" >/dev/null
ctl wait 300 >/dev/null
ctl key Enter >/dev/null
for _ in $(seq 40); do
	ctl wait 250 >/dev/null
	if ctl tree '.sg-list .sg-row' 2>/dev/null | grep -q 'My warriors'; then
		echo "The plugin loads and shows its menu."
		exit 0
	fi
done
echo "The menu never appeared. Tern said:" >&2
tail -20 "$T/log" >&2
exit 1
