#!/bin/sh
# Deploys the ladder to Fly. The app's own token comes from FLY_API_TOKEN or the macOS keychain;
# nobody needs to be signed in to Fly.
set -eu
cd "$(dirname "$0")/.."
: "${FLY_API_TOKEN:=$(/usr/bin/security find-generic-password -a segfight -s segfight-fly-deploy -w)}"
export FLY_API_TOKEN
if [ -n "$(git status --porcelain -- crates/core crates/server Cargo.toml Cargo.lock Dockerfile fly.toml)" ]; then
	echo "Commit your changes first, so that what runs is what the repository says." >&2
	exit 1
fi
flyctl deploy --remote-only --ha=false --app segfight
# Right after a deploy the first answers can fail.
for _ in 1 2 3 4 5 6 7 8 9 10; do
	if curl -fsS --max-time 10 https://segfight.foglet.io/healthz; then
		echo
		exit 0
	fi
	sleep 6
done
echo "The new version does not answer at https://segfight.foglet.io." >&2
exit 1
