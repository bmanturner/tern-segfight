//! The website: the front page, the ladder's page, their files, and the match the first opens with.

use std::fmt::Write as _;
use std::sync::LazyLock;

use rusqlite::Connection;
use segfight_core::film::{Film, thousands};
use segfight_core::{Record, Rules, rulesets};

use crate::seasons::{self, Season};
use crate::views;

/// Rows shown of a ladder.
const SHOWN: u32 = 100;
/// The ladders and their tabs. The first is also at `/ladder`.
const TABS: [(&str, &str); 3] = [
    ("weekly", "This week"),
    ("classic", "Classic"),
    ("experimental", "Experimental"),
];

const FRONT: &str = include_str!("../web/page.html");
const LADDER: &str = include_str!("../web/ladder.html");
pub const STYLE: &str = include_str!("../web/style.css");
pub const SCRIPT: &str = include_str!("../web/city.js");
pub const LETTERING: &[u8] = include_bytes!("../web/anybody.woff2");
pub const MONO: &[u8] = include_bytes!("../web/martian-mono.woff2");
/// The city standing still, for browsers that cannot draw it, and the same for links to the page.
pub const STILL: &[u8] = include_bytes!("../web/city.jpg");
pub const CARD: &[u8] = include_bytes!("../web/card.jpg");

/// The match the page opens with: Carpet Layer against Tax Audit, both house warriors.
pub static OPENING: LazyLock<Record> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../web/opening.json")).expect("the opening match is valid")
});
pub static OPENING_FILM: LazyLock<Film> =
    LazyLock::new(|| Film::of(&OPENING).expect("the opening match can be played"));

/// Changes with the style sheet, the script and the opening film, so that browsers can keep them.
static VERSION: LazyLock<String> = LazyLock::new(|| {
    let film = serde_json::to_string(&*OPENING_FILM).expect("a film is plain data");
    let hash = STYLE
        .bytes()
        .chain(SCRIPT.bytes())
        .chain(film.bytes())
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
});

/// The front page. `watch` is the fight its address asks for: a match's number, or `opening`.
pub fn front(conn: &Connection, watch: Option<&str>) -> rusqlite::Result<String> {
    let (card_title, card_words) = card(conn, watch)?;
    let open = seasons::open(conn)?;
    let week = open.iter().find(|season| season.ladder == "weekly");
    Ok(fill(FRONT, |name| match name {
        "card_title" => card_title.clone(),
        "card_words" => card_words.clone(),
        "week" => escape(week.map_or("", |season| &season.rules.name)),
        "week_line" => week.map_or_else(String::new, |season| {
            format!("This week: {}.", escape(&season.rules.name))
        }),
        "wide" => lettering(&["SEGFIGHT"], 1310, 196),
        "tall" => lettering(&["SEG", "FIGHT"], 700, 180),
        "skyline" => skyline(week.map(|season| season.rules.id.as_str())),
        _ => unreachable!("the template asks for {name}"),
    }))
}

/// What a link to the page says of itself: of the fight it leads to, or of the game.
fn card(conn: &Connection, watch: Option<&str>) -> rusqlite::Result<(String, String)> {
    let stored;
    let record = match watch {
        Some("opening") => Some(&*OPENING),
        Some(text) => {
            stored = match text.parse() {
                Ok(id) => views::record(conn, id)?,
                Err(_) => None,
            };
            stored.as_ref()
        }
        None => None,
    };
    Ok(record.and_then(card_of).unwrap_or_else(|| {
        (
            String::from("Segfight"),
            String::from("Two programs move into one memory. One moves out. Core War for Tern."),
        )
    }))
}

/// The card of one fight. Nothing for a record with fewer than two warriors.
fn card_of(record: &Record) -> Option<(String, String)> {
    let (title, who) = match record.fighters.as_slice() {
        [a, b] => {
            let (a, b) = (escape(&a.name), escape(&b.name));
            (format!("{a} against {b}"), format!("{a} and {b}"))
        }
        [a, rest @ ..] if rest.len() >= 2 => (
            format!("{} against {} others", escape(&a.name), rest.len()),
            format!("{} warriors", record.fighters.len()),
        ),
        _ => return None,
    };
    let turns = record.outcome.turns;
    let unit = if turns == 1 { "turn" } else { "turns" };
    let turns = thousands(turns);
    Some((
        title,
        format!("{who} share one memory for {turns} {unit}. Watch the fight."),
    ))
}

/// The page of one ladder, or nothing when there is no such ladder.
pub fn ladder(conn: &Connection, ladder: &str) -> rusqlite::Result<Option<String>> {
    let Some((_, title)) = TABS.iter().find(|(id, _)| *id == ladder) else {
        return Ok(None);
    };
    let open = seasons::open(conn)?;
    let board = match open.iter().find(|season| season.ladder == ladder) {
        Some(season) => board(conn, season)?,
        None => String::from("<h2>Between weeks</h2><p>The next rules start in a moment.</p>"),
    };
    Ok(Some(fill(LADDER, |name| match name {
        "title" => String::from(*title),
        "tabs" => tabs(ladder),
        "board" => board.clone(),
        _ => unreachable!("the template asks for {name}"),
    })))
}

fn fill(template: &str, value: impl Fn(&str) -> String) -> String {
    let mut html = String::with_capacity(template.len() + 32_768);
    let mut rest = template;
    while let Some((before, after)) = rest.split_once("{{") {
        let (name, after) = after.split_once("}}").expect("the template is closed");
        html += before;
        if name == "version" {
            html += &VERSION;
        } else {
            html += &value(name);
        }
        rest = after;
    }
    html + rest
}

/// The name as an object: slices of it from far to near, towards the city's vanishing point.
fn lettering(lines: &[&str], width: u32, height: u32) -> String {
    const SLICES: u32 = 18;
    const DEEP: [f32; 3] = [0.0, 66.0, 77.0];
    const NEAR: [f32; 3] = [255.0, 74.0, 166.0];
    let middle = f64::from(width) / 2.0;
    let mut svg = String::new();
    for slice in 0..=SLICES {
        let along = f64::from(slice) / f64::from(SLICES);
        let scale = 0.88 + 0.12 * along;
        let fill = if slice == SLICES {
            String::from("#fbffe8")
        } else {
            let mix = |i: usize| (DEEP[i] + (NEAR[i] - DEEP[i]) * along as f32) as u8;
            format!("#{:02x}{:02x}{:02x}", mix(0), mix(1), mix(2))
        };
        let _ = write!(
            svg,
            "<g fill=\"{fill}\" transform=\"translate({:.1} {:.1}) scale({scale:.4})\">",
            middle * (1.0 - scale),
            90.0 * (1.0 - scale),
        );
        for (line, y) in lines.iter().zip((height..).step_by(height as usize + 14)) {
            let _ = write!(
                svg,
                "<text x=\"0\" y=\"{y}\" textLength=\"{width}\" lengthAdjust=\"spacingAndGlyphs\">{line}</text>"
            );
        }
        svg += "</g>";
    }
    svg
}

/// The weekly rules, this week's first, each as a block whose area is its memory.
fn skyline(week: Option<&str>) -> String {
    const DEPTH: f64 = 16.0;
    let rules = rulesets::weekly();
    let first = rules.iter().position(|r| Some(r.id.as_str()) == week);
    let mut html = String::new();
    for (place, rules) in rules[first.unwrap_or(0)..]
        .iter()
        .chain(&rules[..first.unwrap_or(0)])
        .enumerate()
    {
        let side = (f64::from(rules.core_size).sqrt() * 1.6).round();
        let outer = side + DEPTH;
        let now = place == 0 && first.is_some();
        let _ = write!(
            html,
            "<div class=\"week{}\"><svg width=\"{outer}\" height=\"{outer}\" aria-hidden=\"true\">\
             <rect y=\"{DEPTH}\" width=\"{side}\" height=\"{side}\"/>\
             <path class=\"roof\" d=\"M0 {DEPTH}L{DEPTH} 0H{outer}L{side} {DEPTH}Z\"/>\
             <path class=\"wall\" d=\"M{side} {DEPTH}L{outer} 0V{side}L{side} {outer}Z\"/>\
             </svg><div><b>{}</b><p>{}</p></div></div>",
            if now { " now" } else { "" },
            escape(&rules.name),
            escape(&rules.summary),
        );
    }
    html
}

fn tabs(current: &str) -> String {
    let mut html = String::new();
    for (place, (id, title)) in TABS.iter().enumerate() {
        let address = if place == 0 {
            String::from("/ladder")
        } else {
            format!("/ladder/{id}")
        };
        let current = if *id == current {
            " aria-current=\"page\""
        } else {
            ""
        };
        let _ = write!(html, "<a href=\"{address}\"{current}>{title}</a>");
    }
    html
}

fn board(conn: &Connection, season: &Season) -> rusqlite::Result<String> {
    let mut html = format!(
        "<h2>{}</h2><p>{}</p>",
        escape(&season.rules.name),
        about(&season.rules)
    );
    let rows = views::standings(conn, season, SHOWN, 0)?;
    if rows.is_empty() {
        return Ok(html + "<p>Nobody has moved in yet. The first one here is first.</p>");
    }
    html += "<table><thead><tr><th class=\"n\">#</th><th>Warrior</th><th>Player</th>\
             <th class=\"n\">Rating</th><th class=\"n l\">Won</th><th class=\"n l\">Lost</th>\
             <th class=\"n l\">Tied</th></tr></thead><tbody>";
    for row in rows {
        let name = escape(&row.name);
        let latest = views::matches(conn, row.warrior, 1, 0)?;
        let name = match latest.first() {
            Some(latest) => format!(
                "<a href=\"/?watch={}&amp;from={}\">{name}</a>",
                latest.id, season.ladder
            ),
            None => name,
        };
        let score = &row.score;
        let _ = write!(
            html,
            "<tr><td class=\"n\">{}</td><td>{name}</td><td>{}</td><td class=\"n\">{}</td>\
             <td class=\"n l\">{}</td><td class=\"n l\">{}</td><td class=\"n l\">{}</td></tr>",
            score.rank,
            if row.house {
                String::from("the house")
            } else {
                escape(&row.player)
            },
            score.rating,
            score.wins,
            score.losses,
            score.ties,
        );
    }
    html += "</tbody></table>";
    let total = views::count(conn, season)?;
    if total > SHOWN {
        let _ = write!(html, "<p>{} more in the plugin.</p>", total - SHOWN);
    }
    Ok(html)
}

fn about(rules: &Rules) -> String {
    format!(
        "{} {} cells of memory.",
        escape(&rules.summary),
        thousands(rules.core_size)
    )
}

fn escape(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => safe += "&amp;",
            '<' => safe += "&lt;",
            '>' => safe += "&gt;",
            '"' => safe += "&quot;",
            '\'' => safe += "&#39;",
            c => safe.push(c),
        }
    }
    safe
}
