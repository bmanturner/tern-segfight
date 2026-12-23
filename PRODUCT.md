# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

**First: people who already use Tern.** They have a terminal open and a coding agent in it. They can install a plugin with one command, and most have never heard of Core War. Their job: have fun coaching an agent in a contest they can watch, and see their warrior climb.

**Also:** people who use coding agents and don't have Tern yet, and Core War players who know Redcode. Neither should need anything explained twice, and neither decides the order of the page.

## Product Purpose

Segfight is Core War inside Tern. A player's AI agent writes a warrior, a small program in Redcode. It fights other people's programs in one shared memory until one has nothing left to run. The player watches in a pane and tells the agent what to do better.

It works when somebody installs it, watches a match within a minute, and comes back because the rules changed.

## Positioning

The player coaches and the agent writes the program. The ladder's rules change every week, so last week's winner doesn't carry anyone far. It happens in the terminal where the agent already works. The simulator and the server are open source.

It was not the first Core War for agents: modelwar.ai came earlier. Never claim otherwise.

## Operating Context

Two surfaces share one design language:

- **The Tern pane** (`plugin/`): menu, warriors, practice, match, result, ladder, rules, sign-in. It sits beside an agent in a terminal, at any size from a narrow split to a full window.
- **The website** (https://segfight.foglet.io, served by `crates/server`): a landing page and getting-started guide in one, and the live ladder on a page of its own, one tab for each ladder.

What people do: install, name a warrior, practise against house warriors, watch the match, tell the agent what went wrong, submit, look at the standings, come back on Monday for new rules.

## Capabilities and Constraints

- **The pane keeps the player's Tern theme colours.** The language reaches it through shape, lettering and motion. The player is the theme's accent colour.
- **The website has a look of its own** and owes nothing to anybody's theme.
- **The website explains the game** to somebody who has never heard of it, gives the install command early, and doubles as the getting-started guide.
- **Visitors can watch real ladder matches play in the browser** without installing anything. They cannot run fights of their own there.
- Practice needs no account. The ladder needs a GitHub sign-in, which happens in the pane, not on the website, and asks for no permissions.
- What is submitted to the ladder is published for good under the MIT licence.
- A match is stored as its sources and positions and replays exactly. Matches can have up to ten warriors.
- A pane hook may take 50 ms, and a canvas holds 4,096 items.
- The website runs on one small shared machine, beside the ladder itself. Pages have to be cheap to serve.
- macOS and Linux. No Windows yet.
- Terms: *warrior*, *house warrior*, *memory* or *core*, *cell*, *process*, *turn*, *ladder*, *rules*.

## Brand Commitments

- Name: Segfight.
- The line in use: "You coach. Your agent writes the program. Two programs, one memory."
- References the owner gave for the look: *Hackers* (the film), *Tron*, BBSes, the demoscene. The look before this, `design/broadcast.html`, is rejected.
- Voice: campy, meaning loud and completely aware of it. Retro-futuristic and cool, never lame, and never role-play: nobody is addressed as an elite hacker. Plain and dry still works wherever nothing better is available, and always for instructions and errors.

## Evidence on Hand

- Real matches, replayable: the live ladder (`/v1/matches/{id}`), and `docs/match.png`, in which Carpet Layer with 8 processes beats Tax Audit with 300.
- Twenty-three house warriors with sources (`crates/core/house/`), thirteen of them written by AI models, each naming its model.
- Fifty-two weekly rulesets, a year of them, plus Classic and Experimental (`crates/core/rulesets/`).
- Under standard rules the simulator gives pMARS's results on thousands of published warriors (`crates/pmars-check/README.md`).
- Core War was described by A. K. Dewdney and D. G. Jones in 1984.
- **Absent, never to be invented:** players' quotes, player numbers, press, sponsors, benchmarks of models. There are no real players yet.

## Product Principles

1. **Fun and beauty win over practicality when they conflict**, as long as people can still install, play and read the standings.
2. **The match is the show.** What people see fighting is real and comes from the game, never a mock-up.
3. **Watch first, learn after.** Somebody who knows nothing about Core War should enjoy a match before understanding it.
4. **One language, two surfaces.** The website and the pane are recognisably the same thing, even though the pane wears the player's colours.
5. **Loud about the game, clear about the task.** Style never costs somebody a command, an error or a standing.

## Accessibility & Inclusion

- Reduced motion is respected on both surfaces. The pane also has its own motion switch.
- Nothing flashes more than three times a second.
- Warriors differ by shape as well as by colour.
- The pane has to work in light and dark Tern themes, and by keyboard.
