# Segfight

A Tern plugin and an online ladder for Core War.

| Where | What |
|---|---|
| `crates/core` | Assembler, simulator, rulesets, match records, house warriors. Used by both programs |
| `crates/helper` | `segfight`: what the plugin runs, and what a player's agent uses in a warrior's folder |
| `crates/server` | The ladder at segfight.foglet.io: sign-in, submissions, matches, ratings, weekly change |
| `crates/pmars-check` | Compares the simulator with pMARS |
| `plugin/` | The Tern package. `lib/` decides, `pane/` draws, `host.luau` and `window.luau` connect to Tern |
| `PRODUCT.md`, `DESIGN.md` | What Segfight is and for whom; how the website and the pane look, and the rules a change must keep |

Checks: `./scripts/check.sh`. After a change to the simulator or assembler also `scripts/get-pmars.sh` and `scripts/fetch-warriors.sh` once, then `cargo run --release -p pmars-check -- state`, `asm`, `battle` and `rulesets`.

Rules:

- `crates/core` uses integers only, without a clock or randomness of its own. A match is stored as its sources and positions, so every build must play it the same. If a change makes any match come out differently, raise `ENGINE_VERSION`.
- The assembler and the simulator run strangers' code on the server. Nothing in them may grow without a limit, and nothing may panic.
- pMARS is a test tool under the GPL: never read or copy its code here. Published warriors belong to their authors: commit names, links, checksums and results, never sources. House warriors are our own work.
- A ruleset that has been played on the ladder never changes; add another. New fields need a new `RULES_VERSION`, so that old programs refuse them instead of playing something else.
- A change to the helper's commands also updates `crates/helper/templates/AGENTS.md`, the guide players' agents work from.
- After changing Rust, `./scripts/build-helper.sh` puts the helper for this computer into `plugin/bin`; before a release, `--all` builds all four.
- JSON for the plugin never contains `null`; leave the field out.
- The website is `crates/server/web/`, built into the server: no build step, and nothing loaded from elsewhere. `src/page.rs` fills the template.
- `plugin/pane/glyphs.luau` is made by `scripts/lettering.py`. A path in a pane's canvas counts in hundredths of a pixel (Tern 1.0.3), a rectangle in pixels.
- `plugin/lib` and `plugin/pane/{reel,board}.luau` make no `tern` calls, so `luau test/run.luau` covers them.
- Words for players are plain, short and a little dry.

Trying the plugin: never in a Tern somebody works in, since linking a plugin reloads all of them. Start a second one with its own `HOME` and `TERN_DAEMON_SOCKET`, without any other `TERN_*` variable. `tern serve --control SOCKET --out DIR` runs without a window, and `tern ctl --control SOCKET` drives it (`plugins load DIR`, `palette`, `click`, `shot`). `SEGFIGHT_SERVER` points the plugin at another server.

Tern habits worth knowing (1.0.3): a pane hook may take 50 ms; a canvas holds 4,096 items; there is no `style` attribute, so sizes come from classes; a scrolled probe reports the pane's size (`pane` in `ui.luau`).
