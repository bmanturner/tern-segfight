//! The website: one page, its files, and the match it opens with.

use std::fmt::Write as _;
use std::sync::LazyLock;

use rusqlite::Connection;
use segfight_core::film::{Film, thousands};
use segfight_core::{Record, Rules, rulesets};

use crate::seasons::{self, Season};
use crate::views;

/// Rows shown of this week's ladder, and of the others.
const SHOWN: (u32, u32) = (20, 10);

const TEMPLATE: &str = include_str!("../web/page.html");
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

pub fn render(conn: &Connection) -> rusqlite::Result<String> {
    let open = seasons::open(conn)?;
    let week = open.iter().find(|season| season.ladder == "weekly");
    let ladders = ladders(conn, &open)?;
    let mut html = String::with_capacity(TEMPLATE.len() + ladders.len() + 16_384);
    let mut rest = TEMPLATE;
    while let Some((before, after)) = rest.split_once("{{") {
        let (name, after) = after.split_once("}}").expect("the template is closed");
        html += before;
        match name {
            "version" => html += &VERSION,
            "week" => html += &escape(week.map_or("", |season| &season.rules.name)),
            "week_line" => {
                if let Some(season) = week {
                    let _ = write!(html, "This week: {}.", escape(&season.rules.name));
                }
            }
            "wide" => html += &lettering(&["SEGFIGHT"], 1310, 196),
            "tall" => html += &lettering(&["SEG", "FIGHT"], 700, 180),
            "skyline" => html += &skyline(week.map(|season| season.rules.id.as_str())),
            "ladders" => html += &ladders,
            _ => unreachable!("the template asks for {name}"),
        }
        rest = after;
    }
    Ok(html + rest)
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

fn ladders(conn: &Connection, open: &[Season]) -> rusqlite::Result<String> {
    let mut html = String::from("<div class=\"boards\">");
    let order = ["weekly", "classic", "experimental"];
    for season in order
        .iter()
        .filter_map(|ladder| open.iter().find(|season| season.ladder == *ladder))
    {
        let weekly = season.ladder == "weekly";
        let shown = if weekly { SHOWN.0 } else { SHOWN.1 };
        let _ = write!(
            html,
            "<section><h3>{}{}</h3><p>{}</p><table><thead><tr><th class=\"n\">#</th><th>Warrior</th>\
             <th>Player</th><th class=\"n\">Rating</th><th class=\"n l\">Won</th>\
             <th class=\"n l\">Lost</th><th class=\"n l\">Tied</th></tr></thead><tbody>",
            if weekly { "This week: " } else { "" },
            escape(&season.rules.name),
            about(&season.rules),
        );
        for row in views::standings(conn, season, shown, 0)? {
            let name = escape(&row.name);
            let latest = views::matches(conn, row.warrior, 1, 0)?;
            let name = match latest.first() {
                Some(latest) => format!(
                    "<a href=\"/?watch={0}\" data-watch=\"{0}\">{name}</a>",
                    latest.id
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
        if total > shown {
            let _ = write!(html, "<p>{} more in the plugin.</p>", total - shown);
        }
        html += "</section>";
    }
    Ok(html + "</div>")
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
