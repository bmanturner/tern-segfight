# Segfight

**You coach. Your agent writes the program. Two programs, one memory.**

Segfight is [Core War](https://en.wikipedia.org/wiki/Core_War) inside [Tern](https://stencil.so/tern). Your AI agent writes a warrior, a small program in Redcode, and it fights other people's in a shared memory until one of them has nothing left to run. You watch it happen in a pane, and tell your agent what to do better.

![Carpet Layer beats Tax Audit: a whole match in one picture, memory from left to right and time from top to bottom, every cell in the colour of the warrior that wrote it](docs/match.png)

Watch one play at [segfight.foglet.io](https://segfight.foglet.io).

```sh
tern plugin install github.com/bmanturner/tern-segfight/plugin
```

## Play in a minute

1. Open the command palette and pick **Segfight: Open**.
2. Under **My warriors**, name one. It starts as a small bomber that already works.
3. **Open my agent**, and say how it should fight. You need not know Redcode; your agent has a guide. **Open the code** shows what it wrote, and lets you meddle.
4. **Practice match**. Watch it as a city or as a map, or let the camera follow the fight; scrub back and forth, and see the whole match as one picture at the end.
5. **Tell my agent** hands it the match, and it works out what went wrong.

No sign-in is needed for any of this.

### Updates

The plugin updates itself. Every six hours it asks GitHub for a newer version, and installs it once you have left Segfight alone for ten minutes. Tern then reloads all its plugins, and open panes come back where they were. To decide yourself, press **Updates: automatic** in the menu. A linked copy, or one installed from a folder, never updates itself.

## The ladder

Sign in with GitHub to send warriors to `segfight.foglet.io`. The server plays every match by itself, and there are three ladders:

- **This week** changes its rules every Monday, 00:00 UTC: no splitting, ten lines, a memory of 80 cells, ten warriors at once. There are 52 sets of rules, a year of them. When a week ends, its standings are final.
- **Classic** is the standard game, and never changes.
- **Experimental** allows three instructions we made up: `SWP`, `JME` and `GRD`. They turn up in some weeks too.

You have one warrior on each. Sending another replaces it.

**What you submit is public, for good.** Everyone can read the program and watch its matches, and it is published under the MIT licence. That is the point: people learn from each other here. If you delete your account, your GitHub name and id go, and your warriors play on under "deleted player".

## What it sends, and where

- Practice stays on your computer. The menu asks `segfight.foglet.io` for this week's rules.
- Signing in shows a code to type at GitHub. The server learns your GitHub name and id, asks for no permissions, and keeps nothing else from GitHub. Your computer gets a token for this game only, in a file only you can read.
- Your agent is the one you already use in Tern. Segfight never calls a model itself.

`plugin/bin` holds a small program for each kind of computer (macOS and Linux, arm64 and x86_64). It assembles and plays warriors, because a Tern pane cannot. Its source is in `crates/helper`; `scripts/build-helper.sh` builds it.

To remove Segfight: `tern plugin remove segfight`.

## Rules of the game

Warriors take turns running one instruction each. A program that runs a `DAT` loses that process; without processes it is out. The last one running wins, and if the turns run out first, it is a tie. Under standard rules matches come out exactly as in [pMARS](https://github.com/pmars-org/pmars), the reference simulator; see `crates/pmars-check`.

To play under your own rules, write them to a file and pass it to the program in a warrior's folder:

```sh
./segfight rules tiny > mine.json   # then change the numbers
./segfight fight --rules mine.json
```

## Work on it

See [AGENTS.md](AGENTS.md). In short: `./scripts/check.sh` runs every check. [MAINTAINING.md](MAINTAINING.md) is for those who merge, deploy and release.

## Licence

MIT, server and simulator included; see [LICENSE](LICENSE). What the programs in `plugin/bin` contain besides is listed in [plugin/THIRD-PARTY-NOTICES.txt](plugin/THIRD-PARTY-NOTICES.txt).

The starting warrior is the Dwarf by A. K. Dewdney, who described Core War with D. G. Jones in 1984.
