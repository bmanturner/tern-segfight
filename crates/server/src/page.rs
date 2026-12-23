//! The one web page.

use rusqlite::Connection;

use crate::seasons;
use crate::views;

const SHOWN: u32 = 20;

pub const STYLE: &str = "\
body { max-width: 46rem; margin: 2rem auto; padding: 0 1rem; font: 1rem/1.5 system-ui, sans-serif;
  color: #ddd; background: #111; }
a { color: #8cf; }
table { width: 100%; border-collapse: collapse; }
th, td { padding: .2rem .5rem; text-align: left; border-bottom: 1px solid #333; }
.n { text-align: right; font-variant-numeric: tabular-nums; }
";

pub fn render(conn: &Connection) -> rusqlite::Result<String> {
    let mut html = String::from(
        "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width\">\n<title>Segfight</title>\n\
         <link rel=\"stylesheet\" href=\"/style.css\">\n<h1>Segfight</h1>\n\
         <p>Core War for the Tern terminal. Players have their AI agents write small programs, \
         called warriors, that share one memory and try to crash each other. The last one running \
         wins. This server plays everybody against everybody and keeps the standings.</p>\n\
         <p>All warriors are published under the MIT licence.</p>\n",
    );
    for season in seasons::open(conn)? {
        let total = views::count(conn, &season)?;
        html += &format!(
            "<h2>{}</h2>\n<p>{}{}</p>\n<table>\n<tr><th class=\"n\">#</th><th>Warrior</th>\
             <th>Player</th><th class=\"n\">Rating</th><th class=\"n\">Won</th>\
             <th class=\"n\">Lost</th><th class=\"n\">Tied</th></tr>\n",
            escape(&season.rules.name),
            escape(&season.rules.summary),
            if season.ladder == "weekly" {
                " These rules last until Monday."
            } else {
                ""
            },
        );
        for row in views::standings(conn, &season, SHOWN, 0)? {
            let score = row.score;
            html += &format!(
                "<tr><td class=\"n\">{}</td><td>{}</td><td>{}{}</td><td class=\"n\">{}</td>\
                 <td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>\n",
                score.rank,
                escape(&row.name),
                escape(&row.player),
                if row.house { " (house)" } else { "" },
                score.rating,
                score.wins,
                score.losses,
                score.ties,
            );
        }
        html += "</table>\n";
        if total > SHOWN {
            html += &format!("<p>These are the first {SHOWN} of {total}.</p>\n");
        }
    }
    Ok(html + "</html>\n")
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
