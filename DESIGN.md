---
name: Segfight
description: Memory is a city, and a real fight is its weather.
colors:
  ink: "#00303a"
  night: "#00424d"
  teal: "#00827a"
  lime: "#d4ff3a"
  paper: "#fbffe8"
  pink: "#ff4aa6"
  pink-lit: "#ff9ad0"
  horizon-green: "#5fbf4a"
  block-front: "#01606a"
  block-roof: "#59b3ac"
  block-now-wall: "#8a1056"
  table-head: "#8fc7c2"
  picture-dim: "#2a5c3a"
  side-1: "#b3126b"
  side-1-lit: "#ff9ad0"
  side-2: "#1a4fd0"
  side-2-lit: "#e8f6ff"
  side-3: "#8a5a00"
  side-3-lit: "#ffe066"
  side-4: "#5a2bb8"
  side-4-lit: "#c9b0ff"
  side-5: "#a83a12"
  side-5-lit: "#ffb38a"
  side-6: "#0a6b5a"
  side-6-lit: "#7dffd8"
  side-7: "#6b5a3a"
  side-7-lit: "#ffedcf"
  side-8: "#a01414"
  side-8-lit: "#ff7a66"
  side-9: "#5e6b00"
  side-9-lit: "#e6ff70"
  side-10: "#444c5c"
  side-10-lit: "#e4e8f0"
typography:
  wordmark:
    fontFamily: "Anybody"
    fontWeight: 900
    fontVariation: "'wdth' 150"
  headline:
    fontFamily: "Anybody, sans-serif"
    fontSize: "clamp(30px, 4.6vw, 68px)"
    fontWeight: 900
    lineHeight: 1.04
    letterSpacing: "-.02em"
    fontVariation: "'wdth' 125"
  caption:
    fontFamily: "Anybody, sans-serif"
    fontSize: "clamp(24px, 3.4vw, 48px)"
    fontWeight: 900
    lineHeight: 1.08
    fontVariation: "'wdth' 125"
  title:
    fontFamily: "Anybody, sans-serif"
    fontSize: "clamp(22px, 2vw, 30px)"
    fontWeight: 900
    lineHeight: 1.15
    fontVariation: "'wdth' 125"
  body:
    fontFamily: "Anybody, sans-serif"
    fontSize: "clamp(17px, 1.3vw, 20px)"
    fontWeight: 600
    lineHeight: 1.5
  scroller:
    fontFamily: "Anybody"
    fontSize: "28px"
    fontWeight: 900
    fontVariation: "'wdth' 150"
  code:
    fontFamily: "Martian Mono, monospace"
    fontSize: "clamp(12px, .87vw, 15px)"
    fontWeight: 400
    lineHeight: 1.7
rounded:
  none: "0"
spacing:
  edge: "clamp(20px, 3.4vw, 64px)"
  floor: "clamp(56px, 8vw, 120px)"
  pane-page: "20px"
  pane-gap: "14px"
components:
  button-main:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.lime}"
    rounded: "{rounded.none}"
    padding: "14px 24px"
  button-main-hover:
    backgroundColor: "{colors.night}"
    textColor: "{colors.paper}"
  button-copy:
    backgroundColor: "{colors.pink}"
    textColor: "{colors.ink}"
    rounded: "{rounded.none}"
    padding: "0 20px"
  button-copy-hover:
    backgroundColor: "{colors.pink-lit}"
  button-deck:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    rounded: "{rounded.none}"
    padding: "10px 18px"
  command:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    typography: "{typography.code}"
    padding: "20px 16px"
  signpost:
    backgroundColor: "{colors.side-1-lit}"
    textColor: "{colors.ink}"
    padding: "8px 14px 9px"
  listing-panel:
    backgroundColor: "{colors.pink}"
    textColor: "{colors.ink}"
    padding: "clamp(20px, 2.4vw, 36px)"
  quote:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.lime}"
    padding: "18px 22px"
---

# Design System: Segfight

## Overview

**Creative North Star: "The Data City"**

Memory is a city, and the fight is its weather. Every tower is a few cells of the memory of a real match. It lights up and rises when a program writes there. Then it sinks and goes dark. Everything else is built around that picture.

The look comes from *Hackers*, *Tron*, BBSes and the demoscene. It is loud: acid colours, very wide and very heavy letters, a waving line of text on the roof edge. It is also orderly. Corners are square, colours are flat, and rules are thick. Fun and beauty win over practicality, but nobody loses a command, an error or a standing to style.

There are two surfaces. The website has its own colours, called Acid. The Tern pane wears the player's theme. They stay one thing because they share the city, the letters, the scroller, the square blocks and the thick rules. The earlier look, `design/broadcast.html`, is rejected. So is the tidy developer page with a framed screenshot.

**Key Characteristics:**

- A city that plays a real match, on both surfaces.
- Anybody at its widest and heaviest, standing in the city as an object.
- A sine scroller on the roof edge.
- Flat colour, square corners, thick rules, no soft shadows.
- Own colours on the website, the player's colours in the pane.
- Jokes that know they are jokes, next to instructions that are not.

### Voice

Campy, loud and completely aware of it. The joke is about programs, memory or the game itself. It never pretends the reader is somebody else.

- Say the fact, then make the joke, briefly. "Do it again. For ever. It has no other hobbies."
- Instructions, errors, consent and results are plain. "Submitting publishes the whole program, comments included, to everyone and for good, under the MIT licence."
- Buttons say what they do: "Watch this fight", "Copy", "Tell my agent", "Save picture".
- An error says what happened and what comes next: "This fight is no longer kept. Here is another one."
- The scroller has the silliest lines. Nothing that is needed appears only there.
- Write in sentence case. Capitals belong to the name and the scroller.
- Use the terms in `PRODUCT.md`. House warriors belong to "the house".
- Give large numbers commas: "8,000 cells".

## Colors

Acid is a teal night with a lime horizon. Pink and blue-white fight in front of it. The website's tokens are in `crates/server/web/style.css`, its tower colours in `SIDES` in `crates/server/web/city.js`, and the shared picture's colours in `crates/helper/src/picture.rs`.

### Primary

- **Acid Lime** (#d4ff3a): the front of the building. It fills whole floors in flat full strength. On ink it is the scroller, the main button's label, the quote and the ladder's leader. It is also the horizon.

### Secondary

- **Hot Pink** (#ff4aa6): what to press and what is on now. Copy, the time handle, link underlines, the focus outline on dark floors, selected text, this week's block, the listing of the Dwarf. It is also the near end of the name's sides.
- **Lit Pink** (#ff9ad0): pink with light on it. Copy when hovered, the roof and the name of this week's block, and the first side's lit towers.

### Neutral

- **Ink** (#00303a): text on lime and pink, dark floors, command boxes, the scroller's band, the shaded wall of a block. There is no black.
- **Night** (#00424d): the top of the sky, table rules, the main button when hovered, the far end of the name's sides.
- **Deep Teal** (#00827a): the middle of the sky.
- **Paper** (#fbffe8): text on ink and on the sky, and the face of the name. There is no pure white in the page's own colours.
- **Horizon Green** (#5fbf4a): where the lime horizon sinks into the city.
- **Block Teal** (#01606a), **Roof Teal** (#59b3ac) and **Plum Wall** (#8a1056): the front and the roof of a week's block, and the side wall of this week's.
- **Faded Teal** (#8fc7c2): table heads on ink.
- **Moss** (#2a5c3a): quiet words on the lime of the shared picture.

### Sides in the website's city

Each side has a colour long after a write and a lit one just after it. The shader mixes them by how recent the write is. A signpost has its side's lit colour. Sides are numbered in the order of the match.

| Side | Dark | Lit | Tower |
| --- | --- | --- | --- |
| 1 | #b3126b | #ff9ad0 | block |
| 2 | #1a4fd0 | #e8f6ff | tapers |
| 3 | #8a5a00 | #ffe066 | block |
| 4 | #5a2bb8 | #c9b0ff | tapers |
| 5 | #a83a12 | #ffb38a | block |
| 6 | #0a6b5a | #7dffd8 | tapers |
| 7 | #6b5a3a | #ffedcf | block |
| 8 | #a01414 | #ff7a66 | tapers |
| 9 | #5e6b00 | #e6ff70 | block |
| 10 | #444c5c | #e4e8f0 | tapers |

### The shared picture

"Save picture" makes a PNG in the website's colours, whatever the player's theme is. The background is lime, the panel and the text are ink, and quiet words are moss. The player always has the first colour. The rivals follow in this order: #ff4aa6 (the player), #e8f6ff, #ffd93a, #b07cff, #ff8a3a, #3fe0b0, #d9b98a, #ff3a2a, #9ad600, #8a97ad. These are the city's hues in the city's order, but stronger, because a cell is only a few pixels here.

### The pane

The pane's tokens are in `plugin/segfight.css`, on `.sg-root`. The page, text, buttons, rules and errors use Tern's own variables. The player is the accent.

| Token | Value | Use |
| --- | --- | --- |
| `--sg-you` | `var(--accent)` | the player |
| `--sg-f2` | `color-mix(in oklab, var(--ansi1) 25%, light-dark(#c2500a, #fe8a2a))` | the first rival, orange, leaning to the theme's red |
| `--sg-f3` | `light-dark(#a01f6a, #ff7ab8)` | rival |
| `--sg-f4` | `light-dark(#8a6d00, #f2cc3d)` | rival |
| `--sg-f5` | `light-dark(#6a3fc4, #b797ff)` | rival |
| `--sg-f6` | `light-dark(#17745a, #4fd6a8)` | rival |
| `--sg-f7` | `light-dark(#7c4a2a, #d6a37c)` | rival |
| `--sg-f8` | `light-dark(#b3262f, #ff6b6b)` | rival |
| `--sg-f9` | `light-dark(#0f7285, #5fd4ea)` | rival |
| `--sg-f10` | `light-dark(#5c6470, #b9c1cf)` | rival |
| `--sg-front` | `var(--t1)` | the face of letters |
| `--sg-edge` | `color-mix(in oklab, var(--accent) 72%, light-dark(#ffffff, #07070b))` | the sides of letters |
| `--sg-empty` | `color-mix(in oklab, var(--t1) 9%, var(--bg-1))` | a cell nobody has written |
| `--sg-sky` | `linear-gradient(var(--bg-1), color-mix(in oklab, var(--accent) 38%, var(--bg-1)) 58%, var(--bg-1) 86%)` | behind the city |

Every fighter also has a wall (`--sg-w`), a roof (`--sg-r`) and a shaded side (`--sg-s`), mixed from its colour. Walls and roofs come in three steps. For the player:

| Step | Wall | Roof |
| --- | --- | --- |
| 1, long ago | 40% into `--bg-1` | 32% into `--bg-3` |
| 2 | 70% into `--bg-1` | 56% into `--bg-3` |
| 3, just now | the colour itself | 72% into `#ffffff` |

The shaded side is 42% of the colour in `light-dark(#2c2c38, #07070b)`. A new fighter colour needs all seven.

### Named Rules

**The Recent Light Rule.** Light always means a recent write. A bright tower was written a moment ago. Never light one for decoration, for hover or for the winner.

**The Player's Theme Rule.** The pane never takes a colour from the website. The player is the theme's accent. Rival colours come as a light and a dark one.

**The Ink on Pink Rule.** Text on pink or lime is ink. Paper on pink has a contrast of only 3.0:1, ink on pink has 4.6:1.

## Typography

**Display and Body Font:** Anybody (with sans-serif), a variable font from 50% to 150% wide and from 100 to 900 heavy. One family does both jobs. Width and weight make the difference.
**Label/Mono Font:** Martian Mono (with monospace), for code only.

Both are served by the site itself. The pane's running text is Tern's own `var(--sans)`, and its code is `var(--mono)`.

### Hierarchy

- **Wordmark** (900, width 150%): SEGFIGHT across the city, nearly as wide as the window. An SVG, in one line or, on phones, in two.
- **Headline** (900, width 125%, `clamp(30px, 4.6vw, 68px)`, 1.04, -.02em): one for each floor, a full sentence more often than a label. The line beside the first command is smaller, `clamp(27px, 2.6vw, 44px)`.
- **Caption** (900, width 125%, `clamp(24px, 3.4vw, 48px)`, 1.08): what is happening in the match, in the sky, while somebody watches. At most 24ch wide.
- **Title** (900, width 125%, `clamp(22px, 2vw, 30px)`, 1.15): steps and ladders.
- **Body** (600, `clamp(17px, 1.3vw, 20px)`, 1.5): at most 66ch wide. Anybody is never lighter than 600 here.
- **Buttons and names** (800 or 900): the main button is 900 at width 120%, a warrior on a signpost is 900 at 130%.
- **Scroller** (900, width 150%, 28px): capitals only.
- **Code** (400, `clamp(12px, .87vw, 15px)`, 1.7): commands, listings and the programs on the towers.

Turns, process counts and tables use `tabular-nums`.

### The pane's letters

A pane cannot load a typeface, but its canvas draws paths. So `scripts/lettering.py` turns Anybody at width 150 and weight 900 into outlines, in `plugin/pane/glyphs.luau`. Capitals are 100 units high. `plugin/pane/lettering.luau` sets them.

| Words | Height of a capital |
| --- | --- |
| SEGFIGHT on the menu | width / 11.9, from 24 to 92 |
| A screen's title and the result | width × 0.068, from 26 to 60 |
| The two names over a match | width × 0.045, from 18 to 44 |
| Section titles | 15, flat |
| The scroller | 17 |

Long words get smaller first, then break into two lines. The file covers printable ASCII. A name with any other letter is set as ordinary heavy text (`.sg-plain`), whole, never half in one and half in the other. The drawing carries the words as its `aria-label`. `glyphs.luau` is generated: change the script, not the file.

The pane's own text is 14px on a line height of 1.5, rows are 16px, the commentary is 19px at weight 800, and source code is 12.5px.

### Named Rules

**The Wide and Heavy Rule.** Headlines and titles are Anybody at 900 and at least 115% wide. In the pane they are drawn from the outlines. Never put a lookalike font in their place.

**The Mono Is Code Rule.** Mono is for code, commands, paths and addresses, and for the sign-in code. It is not a costume for labels.

## Layout

The website has two pages. The front page is the city, then the front of a building, floor by floor. Floors run the full width of the window and change colour as they go down: lime, ink, lime, the sky with the rules, lime. The ladder's page is a sky with the title, then ink with the standings, then lime. Content starts at `--edge` (`clamp(20px, 3.4vw, 64px)`). Floors have `--floor` (`clamp(56px, 8vw, 120px)`) above and below. There is no centred column.

- **City:** `min(72svh, 760px)` high and at least 460px, so that the first line and the install command stay in the first screen. While somebody watches, it is 100svh.
- **Two columns:** 6 to 7 beside the first command and at the end, 5 to 8 for the steps. The explanation has equal ones.
- **The street of rules:** it runs past both edges of the window and scrolls sideways.
- **Phones, up to 760px:** one column, the name in two lines, Copy below its command, and the won, lost and tied columns go. "Watch this fight" comes before the command. The city is `min(50svh, 520px)` high and at least 380px.

The pane has one column, at most 1080px wide, with 20px around it and 14px between things. Below 560px the player column goes, and in a match the slider gets a line of its own. The city takes what height is left, from 160 to 900.

A pane has no style attribute. Heights of drawings are classes, `.sg-y16` to `.sg-y900`: in steps of 4 up to 240, then in steps of 20. A new height has to be one of them.

## Elevation & Depth

There are no soft shadows and no blur. Depth is drawn: things have a front, a roof and a wall, each in its own flat colour.

- **The name on the website:** 19 layers in one SVG, from a scale of 0.88 to 1, towards the city's vanishing point. The sides go from night to pink, the face is paper.
- **Names and titles in the pane:** 16 slices behind the face, which make for one point. The sides are `--sg-edge`, or the fighter's shaded colour.
- **The shared picture:** the headline has 14 steps of depth in the winner's colour. A tie has none.
- **Order:** the city, the name, the signposts and the caption, the controls.

### Shadow Vocabulary

- **Pane focus** (`box-shadow: 0 0 0 2px var(--accent-ring)`): a ring around the button, row or field with the focus. It is the only `box-shadow` there is.

### Named Rules

**The Built, Not Floating Rule.** If something needs depth, give it a roof and a wall, or sides that go to a vanishing point. Never a soft shadow.

## Shapes

Corners are square everywhere (0). Tern's own slider and select keep the shape Tern gives them.

- **Block:** a front, a lighter roof and a darker wall. Towers and the weeks' memories are blocks. In the street of rules the roof and the wall are 16px deep.
- **Taper:** the same block, narrower at the top. It belongs to every second side.
- **Signpost:** a flat board on two ink posts, each 5px wide.
- **Rules:** thick. On the website, 4px above each step and 2px under table rows. In the pane 3px, in full text colour above a list.
- **Underlines:** 3px thick, 5px below the text. In the standings they are 2px.

### Named Rules

**The Shape Tells Sides Rule.** In a match of two, the sides always differ by shape as well as by colour. In the city, sides 1, 3, 5 and so on are blocks, and sides 2, 4, 6 and so on taper. The pane counts from the player, so the player is always a block. In a match's picture the player's marks fill their row and the rivals' are half as high. With more than two sides some share a shape, so names and process counts always stand beside the city.

**The Square Corner Rule.** Corners have a radius of 0. No pills and no rounded cards.

## Components

### The city

The signature of both surfaces. A tower means the same in both:

- **Place:** a few neighbouring cells. Memory is a ring, so the streets repeat past the edges.
- **Colour:** who wrote there last. If the cells of a tower differ, the newest write counts.
- **Height and light:** how recent that write is. Both fade together.
- **Shape:** which side it is.
- **Flat and dull:** nobody has written there.

| | Website, `city.js` | Pane, `board.luau` |
| --- | --- | --- |
| Drawn with | WebGL 2, one box in many copies | paths on Tern's canvas |
| View | flies over the streets, horizon at 0.34 of the height | from above, horizon over the picture; City, Map or Follow, see below |
| Cells in a tower | size / 2000, at least 1 | what fits 12 to 36 columns and 6 to 24 rows |
| Fading | by 60 frames | by 45 frames, after rising over 3 |
| Light | smooth | three steps, at 0.15 and 0.55 |
| On the walls | the first two warriors' own code, on near and lit towers | nothing |
| First side | the first in the match | always the player |

A match in the pane has three views, as buttons beside Back. The choice is remembered.

- **City**, where everybody starts: all of memory, in towers.
- **Map:** the same streets from straight above, and every cell for itself. The city shows only the latest write in a tower, so only the map shows truly who owns how much. The player's bars fill a street, a rival's take half of it.
- **Follow:** the city, and close shots of a quarter of memory where most cells change hands. There a tower is one or two cells. `camera.luau` plans the shots before the match plays: each lasts 3 seconds or more, and the camera only moves along the streets' order, never sideways. Fights that are all over the place stay wide, and a quiet word beside the buttons says so. Below 560px and in memories of 200 cells or fewer there is no Follow.

All three are poses of one camera, so the way between them is a move and not a cut, and a street never changes its order.

The website's sky is a CSS gradient behind the canvas. Its lime is at 34%, where the shader has its horizon. Change both or neither. Far towers fade into the green of that horizon.

The website opens with a stored match between two house warriors, and `?watch=` with a ladder match. Back to the street returns to the opening match; with `&from=` it is Back to the ladder, and returns to that tab. Without WebGL 2 there is a still picture, `city.jpg`, the front page offers no match, and a link to one says why it cannot be shown. The pane's menu shows this week's memory before anybody has moved in: empty, at its real size.

### Scroller

One line of capitals waves along the roof edge. On the website it is lime on ink, 66px high, and its sentences take facts from the match as it plays. In the pane it is the accent on `--bg-1`, on the menu only, 40px high. Sentences are parted by a slash with room around it. It is decoration and hidden from screen readers.

### Captions

The website's caption and the pane's commentary tell the same story. A line stays up until the next one, so it describes an event that stays true: "has passed 1,000 processes", "fell to its last process", "has lost most of its 300 processes". Never put a live number in a line. Live counts belong to the signs.

### Signposts

The name of each warrior, and under it the live process count. The board has the side's lit colour, the text is ink, the padding is `8px 14px 9px`. A warrior with no process left says "out" and fades to .45. With more than two warriors the signs become small tags without posts.

In the pane, two names stand over the city in the game's letters, the player on the left. More than two become a grid of names in their colours. A dead one is faded and struck through.

### Blocks of rules

Each week is a block with roof and wall, and the area of its front is the size of that week's memory. A side is `sqrt(cells) × 1.6` pixels. This week's comes first and is pink, the others are teal. Name and summary stand below on ink.

### Buttons

Flat, square and heavy. Colours change at once on hover, without a transition.

- **Main, website:** lime on ink, `14px 24px`. On hover, paper on night.
- **Copy:** ink on pink, at the end of a command box. On hover, lit pink. It says "Copied" for two seconds, or "Selected" if the clipboard is closed to it.
- **Controls while watching:** paper on ink, on a lime bar.
- **Main, pane** (`.sg-go`): `--bg-3` on the accent, weight 900. At most one on a screen.
- **Ordinary, pane** (`.sg-btn`): `--t1` on `--fill-2`, weight 800, `8px 15px`. On hover `--fill-3`.
- **Chosen, pane** (`.sg-on`): `--bg-3` on `--t1`.
- **Back** (`.sg-quiet`): words only, in `--t3`.
- **Not available** (`.sg-off`): .45 opacity.

Focus on the website is a 3px outline, 3px away. Its colour has to stand out from the floor: pink on dark, ink on lime. Inside a command box it is paper and lies 6px inside the button. In the pane it is the accent ring, on buttons, rows and fields.

### Command box

An ink box with the command in Martian Mono and Copy at its end. It appears in the first screen, in the first step and at the end of the page. The command wraps and is never cut.

### Rows and lists

In the pane, a list is a stack of full-width buttons: a heavy name at the left, a quiet note at the right, a 3px rule below. Hovered or picked, the whole row takes the accent.

### Tables

Standings are plain tables. Numbers are at the right, the warrior is heavy, rules run across only. On the website, the leader is larger, lime and wide, and a warrior's name plays its latest match. That name has a 2px teal underline, which turns pink when the row is hovered or the name has the focus. In the pane the whole row is the button, takes the accent when hovered or focused, and the player's own rows are in the accent.

### Tabs

The ladders are at `/ladder`, `/ladder/classic` and `/ladder/experimental`. Their tabs are plain links that look like blocks on the horizon: teal, paper letters. The open one is taller, ink with lime letters, and runs into the floor below without a line. On a phone the three share the width.

### Inputs

- **Text, pane:** `--bg-1` with a 3px border in `--l3`, square, `6px 10px`.
- **Time, website:** a 10px ink track and a pink handle with a 3px ink border.
- **Time, pane:** Tern's own slider.

### Notices

An error in the pane is a box with a 3px border in `--bad`, in plain text. The same box asks for attention before something final, such as publishing a program.

### Listing and quote

The Dwarf's program stands on a pink panel, each instruction in mono with a plain sentence below. What a person told an agent stands in a box of ink, in lime.

### The match picture

The whole match in one drawing: memory from left to right, time from top to bottom. The pane's result shows it in the player's colours. "Save picture" makes a PNG of 1600 × 1000 in Acid, with the headline, the reason and the names.

### Motion

The match is what moves. Interface motion stays small.

| What | Website | Pane |
| --- | --- | --- |
| Match | 20 frames a second | the whole film in 10 to 34 seconds, at 1×, 2× or 4× |
| Pictures | every animation frame | every 33 ms, or 80 ms when calm |
| Flight | 0.22 streets a second | none in City and Map; in Follow, what the planned shot needs |
| Between views | | 500 ms; between Follow's shots 600 ms. None when calm |
| Scroller | 120 px a second, waves by 9 px | 70 px a second, rests after 90 seconds |
| End | holds 5 seconds, then again. When watching, it stops | holds 1400 ms, then the result |

- When somebody starts to watch, the name leaves upwards in `.9s cubic-bezier(.16, 1, .3, 1)`, and the caption appears in .4s.
- Dragging across the website's city moves time, and the `ew-resize` cursor says so. The window's width is the whole match. The slider does the same by keyboard, and Escape leaves.
- In the pane, space plays, the arrows go one frame, `c` changes the view, and Escape goes back. After a click with the mouse the keys belong to the match again. A button reached with Tab keeps the space bar for itself.
- With reduced motion, the website opens paused at frame 840 of the match. There is no flight, no running scroller, no smooth scrolling and no transition. Play still works.
- The pane has a switch on its menu: "Motion: full" or "Motion: calm". Calm rests the scroller, draws the match less often, and makes the camera cut between shots that stand still. The system's reduced motion does the same, whatever the switch says.
- A pane cannot ask for that system setting. So the style sheet makes `.sg-probe-inner` 200% wide instead of 300%, and `ui.luau` hears the width. Keep the two in step.
- The website stops drawing when the city is out of sight or the tab is hidden.
- A write lights a tower, and the light then fades slowly. More writes keep it lit. Nothing may flash more than three times a second.

### Limits of the pane

A canvas holds 4,096 items, and a hook may take 50 ms. So the city joins towers of one look into one path, and the match picture is drawn a few strips at a time. Tern 1.0.3 reads a path's numbers as hundredths of a pixel, so drawings with paths are scaled by 100. Keep this in any new drawing.

## Do's and Don'ts

### Do:

- **Do** let light and height mean a recent write, and nothing else.
- **Do** show real matches only, from the game's own records. The city, the counts and the captions all come from the same match.
- **Do** make sides differ by shape as well as by colour.
- **Do** keep a tower's meaning the same in `city.js` and `board.luau`. Change both together.
- **Do** keep the player on the accent, on the left and as a block in the pane.
- **Do** test the pane in a light and a dark theme, and below 560px.
- **Do** draw a block's size from the real memory size.
- **Do** keep the install command in the first screen, with Copy.
- **Do** give every new movement a still form for reduced motion and for "Motion: calm".
- **Do** write errors, instructions and consent plainly.

### Don't:

- **Don't** fake a fight, a standing, a quote or a number of players.
- **Don't** put the website's colours into the pane.
- **Don't** round corners or add soft shadows.
- **Don't** put paper text on pink. Straight on lime, text is ink, or moss for quiet words in the shared picture.
- **Don't** move the horizon in the shader without the 34% in the sky.
- **Don't** let anything flash more than three times a second.
- **Don't** put anything people need into the scroller alone.
- **Don't** address the reader as an elite hacker, or play any other role.
- **Don't** set part of a name in the game's letters and the rest in others.
- **Don't** edit `glyphs.luau` by hand.
