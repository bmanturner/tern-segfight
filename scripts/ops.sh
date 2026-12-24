#!/bin/bash
# Looks after the live server: ops.sh ACTION [TARGET]. See MAINTAINING.md.
# The ops workflow runs this where everybody can read along. So it prints no names of players, and
# of the server's log only what the server itself wrote.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -z "${FLY_API_TOKEN:-}" ]; then
	FLY_API_TOKEN=$(/usr/bin/security find-generic-password -a segfight -s segfight-fly-deploy -w)
fi
export FLY_API_TOKEN
APP=segfight
action=${1:?which action?}
target=${2:-}

stop() { echo "$1" >&2; exit 1; }
sure() { [ "${SURE:-}" = true ] || stop "This cannot be undone. Tick the box, or set SURE=true."; }
number() { [[ $target =~ ^[0-9]+$ ]] || stop "The target must be a number."; }
admin() {
	local out
	# Its first line names an address inside Fly.
	out=$(flyctl ssh console --app $APP --command "segfight-server admin $*" 2>&1) || {
		grep -v '^Connecting to' <<<"$out" >&2
		return 1
	}
	grep -v '^Connecting to' <<<"$out" || true
}

case $action in
status)
	flyctl releases --app $APP --image --json | jq -r '"release\tdate\timage", (.[:8][] | "\(.Version)\t\(.CreatedAt)\t\(.ImageRef | sub(".*:"; ""))")'
	flyctl status --app $APP --json | jq -r '.Machines[] | "machine \(.id): \(.state), checks: \([.checks[]?.status] | join(", "))"'
	curl -fsS --max-time 10 https://segfight.foglet.io/healthz
	echo
	admin list seasons
	;;
logs)
	flyctl logs --app $APP --no-tail --json |
		jq -r '"\(.timestamp) \(.message)"' |
		grep -E '^[^ ]+ (listening on|GitHub:|database:|scheduler:|segfight-server:|thread .* panicked|Health check)' ||
		echo "The server has had nothing to say lately."
	;;
restart)
	flyctl apps restart $APP
	;;
roll-back)
	[ -z "$target" ] || number
	image=$(flyctl releases --app $APP --image --json | jq -r --arg wanted "$target" '
		.[0].ImageRef as $now |
		if $wanted == "" then map(select(.ImageRef != $now))[0] else map(select(.Version == ($wanted | tonumber)))[0] end
		| .ImageRef // empty')
	[ -n "$image" ] || stop "There is no such release."
	echo "Going back to $image."
	flyctl deploy --app $APP --ha=false --image "$image"
	curl -fsS --retry 10 --retry-delay 6 --retry-all-errors --max-time 10 https://segfight.foglet.io/healthz
	echo
	;;
backup)
	volume=$(flyctl volumes list --app $APP --json | jq -r '.[0].id')
	flyctl volumes snapshots create "$volume" --app $APP
	flyctl volumes snapshots list "$volume" --app $APP
	;;
find-player)
	[ -n "$target" ] || stop "Whose number? Give a name."
	id=$(admin list players | awk -F'\t' -v name="$target" 'NR > 1 && tolower($2) == tolower(name) { print $1 }')
	[ -n "$id" ] || stop "Nobody has that name."
	echo "The player's number is $id."
	;;
list-deleted)
	admin list players | awk -F'\t' 'NR > 1 && $4 ~ /deleted/ { print $1; n++ } END { print n + 0, "deleted" }'
	;;
hide-name | show-name | hide-warrior | show-warrior | block | unblock | let-back)
	number
	admin "$action" "$target"
	echo "Done."
	;;
delete-account)
	number
	sure
	admin delete-account "$target" --yes
	echo "Done."
	;;
next-week)
	sure
	admin next-week
	;;
*) stop "There is no action $action." ;;
esac
