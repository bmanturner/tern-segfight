# Maintaining Segfight

Everything here happens on GitHub. You need write access to this repository, and no Fly account.

**All of it is public.** Anybody can read the logs of a workflow. The actions below print no names of players, and what you type as `target` does not show if it is a name. Do not put anything private into a commit, a pull request or a workflow.

## Change something

1. Open a pull request. `./scripts/check.sh` runs the same checks on your computer; `AGENTS.md` has the rules of the code.
2. When both checks are green, merge it. Nobody has to approve.

## Deploy the server

Merging does it, when the change touches the server. **Actions → deploy → Run workflow** does it by hand. It runs the checks, builds, restarts the server and waits for https://segfight.foglet.io to answer. Players notice a few seconds at most.

If the new version is bad, run **ops** with `roll-back`, then revert the change on main. Otherwise the next deploy brings it back.

## Change the database

A new column or table is a **migration**: a small SQL file that the live server runs once, when it starts with it.

1. Add `crates/server/migrations/003-what-it-does.sql`, with the next number. The top of `crates/server/src/migrations.rs` has the rules.
2. Name it in `ALL` in that file.
3. `cargo test -p segfight-server` runs it on a small database from launch, with something in every table.

All that is due runs as one step. If any of it fails, the database stays as it was, the new server does not start, and `roll-back` brings the old one back.

Once a migration has run, `roll-back` to a build before it no longer works: the older server refuses the newer database. Fix it with another change. The server also keeps a copy from just before, for seven days, but going back to that loses everything since; only @bmanturner can.

## Release the plugin

Players' copies install a new version by themselves within hours, so try your change in Tern first (`./scripts/build-helper.sh`, then `./scripts/try-plugin.sh`; the end of `AGENTS.md` says how to look at it without disturbing the Tern you work in).

1. Merge a pull request that adds `## 0.3.1` to `CHANGELOG.md`, for players to read.
2. **Actions → release → Run workflow**, with `0.3.1`. Tick **rehearse** to do everything but publish. You need no Mac for either.

It builds the helper for all four systems, runs the checks, loads the plugin in a real Tern, and only then pushes the version and its tag. No released version can be taken back: release a higher one that fixes it.

## Look after the server

**Actions → ops → Run workflow.** Pick an action, and give a `target` where one is needed.

| Action | Target | What it does |
| --- | --- | --- |
| `status` | | Releases, machine, health, and the weeks |
| `logs` | | What the server wrote lately |
| `restart` | | Restarts it. Nothing is lost |
| `roll-back` | a release, or nothing | Runs an earlier build again, by default the one before |
| `backup` | | A snapshot of the database's disk, kept at Fly for seven days. Fly also makes one every day |
| `find-player` | a player's name | Their number, which the actions below want |
| `list-deleted` | | The numbers of deleted accounts |
| `hide-name`, `show-name` | a player's number | Shows "hidden name" instead of a bad name, or the name again |
| `hide-warrior`, `show-warrior` | a warrior's number | Takes a warrior out of sight, or brings it back |
| `block`, `unblock` | a player's number | Keeps a player out, or lets them in |
| `delete-account` | a player's number | For good. Their warriors stay, without a name. Tick the box |
| `let-back` | a player's number | Lets a deleted player sign in before their 30 days are over |
| `next-week` | | Ends this week now. Cannot be undone. Tick the box |

A warrior's number is `warrior` in https://segfight.foglet.io/v1/seasons/classic/standings. For another ladder, put `experimental` or `week-1` in place of `classic`.

## Never

- **Change `SEGFIGHT_SECRET`** at Fly. The database belongs to that one value.
- **Change a migration that is on main.** The live server has run it and will not run it again. Add another.
- **Run a second machine.** The database is a file on one disk.
- **Change a ruleset that has been played**, or how a match comes out, without what `AGENTS.md` asks for.

## Ask @bmanturner

He owns what a repository cannot hold: the Fly account and its bill, the domain, the GitHub app players sign in with, and this repository's settings and secrets. Also ask him to restore the database: there is no button for it.

- **From the copy a migration left**:
  `flyctl ssh console -a segfight -C "segfight-server admin restore 003 --yes"`
  and then `roll-back` to the last release before that migration (`status` lists them). The server goes back to the copy when it starts, so a build that has the migration would only run it again.
- **From one of Fly's snapshots**, which replaces the disk. Nobody has tried that yet.
