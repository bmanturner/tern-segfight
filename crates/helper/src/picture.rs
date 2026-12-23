//! A match as a PNG to share: the whole match as one picture, with the words that explain it.

use ab_glyph::{Font, FontRef, GlyphId, PxScale, point};
use segfight_core::Record;

use segfight_core::film::Film;

type Colour = [u8; 3];

const WIDTH: i32 = 1600;
const HEIGHT: i32 = 1000;
const LEFT: i32 = 50;
const RIGHT: i32 = WIDTH - LEFT;
/// The match picture. Most films have 500 columns and 200 rows: three pixels each.
const PANEL_WIDTH: i32 = RIGHT - LEFT;
const PANEL_HEIGHT: i32 = 600;

/// The website's colours: ink on a lime building front, and the match behind a dark window.
const BACKGROUND: Colour = [0xd4, 0xff, 0x3a];
const PANEL: Colour = [0x00, 0x30, 0x3a];
const TEXT: Colour = PANEL;
const DIM: Colour = [0x2a, 0x5c, 0x3a];
/// The player's colour, then the rivals': the city's hues (`web/city.js`), stronger, as a cell is
/// only a few pixels here.
const FIGHTERS: [Colour; 10] = [
    [0xff, 0x4a, 0xa6],
    [0xe8, 0xf6, 0xff],
    [0xff, 0xd9, 0x3a],
    [0xb0, 0x7c, 0xff],
    [0xff, 0x8a, 0x3a],
    [0x3f, 0xe0, 0xb0],
    [0xd9, 0xb9, 0x8a],
    [0xff, 0x3a, 0x2a],
    [0x9a, 0xd6, 0x00],
    [0x8a, 0x97, 0xad],
];

const SITE: &str = "segfight.foglet.io";

const HEADLINE: f32 = 120.0;
const SMALLEST_HEADLINE: f32 = 64.0;
/// How far the headline stands out, in the winner's colour.
const DEPTH: i32 = 14;
const REASON: f32 = 34.0;
const SMALLEST_REASON: f32 = 24.0;
const SMALL: f32 = 24.0;
/// From a fighter's sign to its name, and from there to the next sign.
const SIGN: i32 = 28;
const BETWEEN: i32 = 36;

/// The picture as a PNG, with `side` as the player.
pub fn draw(film: &Film, side: usize) -> Vec<u8> {
    let bold = Face::new(include_bytes!("../fonts/Anybody-Wide-Black.ttf"), -0.01);
    let plain = Face::new(include_bytes!("../fonts/Anybody-SemiBold.ttf"), 0.0);
    let colour = |who: usize| match who {
        _ if who == side => FIGHTERS[0],
        _ if who < side => FIGHTERS[who + 1],
        _ => FIGHTERS[who],
    };

    // Everything is measured first, so that it can stand in the middle.
    let (name, rest) = match film.winner {
        // Only the name may be cut, never "wins".
        Some(who) => {
            let name = film.fighters[who].name.as_str();
            film.headline
                .strip_prefix(name)
                .map_or((film.headline.as_str(), ""), |rest| (name, rest))
        }
        None => (film.headline.as_str(), ""),
    };
    let headline_size = bold.size_for(&film.headline, HEADLINE, SMALLEST_HEADLINE);
    let headline = bold.cut(name, rest, headline_size, PANEL_WIDTH as f32);

    let text = film.reason.as_str();
    // Two sentences may need two lines. A name can hold a full stop too, so the middle one counts.
    let middle = text
        .match_indices(". ")
        .map(|(at, _)| at + 1)
        .min_by_key(|at| at.abs_diff(text.len() / 2));
    let reason = match middle {
        Some(at) if plain.width(text, REASON) > PANEL_WIDTH as f32 => {
            vec![&text[..at], &text[at + 1..]]
        }
        _ => vec![text],
    };
    let reason_size = reason
        .iter()
        .map(|line| plain.size_for(line, REASON, SMALLEST_REASON))
        .fold(REASON, f32::min);

    let names: Vec<&str> = film.fighters.iter().map(|f| f.name.as_str()).collect();
    let rules = plain.cut(
        &format!("Core War: {}", film.rules.name),
        "",
        SMALL,
        PANEL_WIDTH as f32 * 0.4,
    );
    let about = format!("{rules}   {SITE}");
    let about_width = plain.width(&about, SMALL).ceil() as i32;
    let widths: Vec<i32> = names
        .iter()
        .map(|name| SIGN + plain.width(name, SMALL).ceil() as i32 + BETWEEN)
        .collect();
    let in_one_line = widths.iter().sum::<i32>() + about_width <= PANEL_WIDTH;
    let columns = if widths.iter().all(|w| w * names.len() as i32 <= PANEL_WIDTH) {
        names.len()
    } else {
        names.len().div_ceil(2)
    };
    let name_rows = if in_one_line {
        0
    } else {
        names.len().div_ceil(columns) as i32
    };

    let reason_step = (reason_size * 1.25) as i32;
    let headline_height = bold.capital(headline_size) as i32;
    let above =
        headline_height + 24 + reason_step * reason.len() as i32 + 50 + plain.capital(SMALL) as i32;
    let below = 40 + 34 * name_rows;
    let top = (HEIGHT - above - PANEL_HEIGHT - below) / 2 + above;

    let mut canvas = Canvas::new();
    let mut baseline = top - above + headline_height;
    if let Some(winner) = film.winner {
        for far in (1..=DEPTH).rev() {
            let up = baseline - far / 2;
            canvas.text(
                &bold,
                headline_size,
                LEFT + far,
                up,
                colour(winner),
                &headline,
            );
        }
    }
    canvas.text(&bold, headline_size, LEFT, baseline, TEXT, &headline);
    baseline += 24;
    for line in &reason {
        baseline += reason_step;
        let line = plain.cut(line, "", reason_size, PANEL_WIDTH as f32);
        canvas.text(&plain, reason_size, LEFT, baseline, TEXT, &line);
    }

    baseline = top - 14;
    let last = (film.rules.core_size - 1).to_string();
    let time = "time runs down";
    let width = |text: &str| plain.width(text, SMALL) as i32;
    canvas.text(&plain, SMALL, LEFT, baseline, DIM, "address 0");
    canvas.text(
        &plain,
        SMALL,
        (WIDTH - width(time)) / 2,
        baseline,
        DIM,
        time,
    );
    canvas.text(&plain, SMALL, RIGHT - width(&last), baseline, DIM, &last);

    canvas.film(film, top, side, colour);

    baseline = top + PANEL_HEIGHT + 40;
    let mut x = LEFT;
    for (who, name) in names.iter().enumerate() {
        let mut room = PANEL_WIDTH;
        if !in_one_line {
            room /= columns as i32;
            x = LEFT + (who % columns) as i32 * room;
            baseline = top + PANEL_HEIGHT + 40 + 34 * (who / columns) as i32;
        }
        let height = plain.capital(SMALL) as i32;
        let (down, height) = mark(height, who == side);
        let sign_top = baseline - plain.capital(SMALL) as i32 + down;
        canvas.fill(x, sign_top, SIGN - 10, height, colour(who));
        let name = plain.cut(name, "", SMALL, (room - SIGN - BETWEEN / 2) as f32);
        canvas.text(&plain, SMALL, x + SIGN, baseline, TEXT, &name);
        x += widths[who];
    }
    baseline = top + PANEL_HEIGHT + below;
    if in_one_line {
        canvas.text(&plain, SMALL, RIGHT - about_width, baseline, DIM, &about);
    } else {
        canvas.text(&plain, SMALL, LEFT, baseline, DIM, &rules);
        canvas.text(&plain, SMALL, RIGHT - width(SITE), baseline, DIM, SITE);
    }
    canvas.png()
}

/// Where a mark starts and how tall it is in a row of `height`: the player's fill it, the rivals'
/// are thinner, so that the sides differ by shape as well.
fn mark(height: i32, is_player: bool) -> (i32, i32) {
    let tall = if is_player { height } else { (height + 1) / 2 };
    ((height - tall) / 2, tall)
}

/// What to call the picture's file: the fighters and the match, without anything a file system or
/// a shell could stumble over.
pub fn title(record: &Record) -> String {
    let names: Vec<String> = record
        .fighters
        .iter()
        .take(2)
        .map(|fighter| file_part(&fighter.name, 80))
        .collect();
    let who = match record.fighters.len() {
        0..=2 => names.join(" vs "),
        n => format!("{} and {} others", names[0], n - 1),
    };
    format!("{who} {}", file_part(&record.outcome.fingerprint, 8))
}

fn file_part(text: &str, most_bytes: usize) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let c = match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '$' | '`' => '-',
            c if c.is_control() || is_invisible(c) => continue,
            c => c,
        };
        if out.len() + c.len_utf8() > most_bytes {
            break;
        }
        out.push(c);
    }
    let out = out.trim_matches(|c: char| c == '.' || c == '-' || c.is_whitespace());
    if out.is_empty() {
        "unnamed".into()
    } else {
        out.into()
    }
}

/// Characters that only direct others and have no look of their own.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

/// Accents that are characters of their own, as macOS writes them in file names.
fn is_accent(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

struct Face {
    font: FontRef<'static>,
    /// Extra space after each character, in ems.
    tracking: f32,
}

/// What stands for a character.
enum Shape {
    Glyph(GlyphId),
    /// The font lacks it.
    Box,
}

/// How wide the box for a missing character is, and the space around it, in ems.
const BOX: f32 = 0.56;
const BOX_SIDE: f32 = 0.06;

impl Face {
    fn new(bytes: &'static [u8], tracking: f32) -> Face {
        Face {
            font: FontRef::try_from_slice(bytes).expect("the font is built in"),
            tracking,
        }
    }

    fn em(&self) -> f32 {
        self.font.units_per_em().expect("the font is built in")
    }

    /// Where each character of `text` stands and where it ends, in ems, with its place in `text`.
    fn lay<'a>(&'a self, text: &'a str) -> impl Iterator<Item = (usize, Shape, f32, f32)> + 'a {
        let em = self.em();
        let mut x = 0.0;
        let mut last = None;
        // The middle of the last character, for accents that come after their letter.
        let mut middle = 0.0;
        text.char_indices()
            .filter(|&(_, c)| !is_invisible(c))
            .filter_map(move |(at, c)| {
                let id = self.font.glyph_id(c);
                if is_accent(c) {
                    let from = middle - self.middle(id);
                    return (id.0 != 0).then_some((at, Shape::Glyph(id), from, x));
                }
                let (shape, width) = if id.0 == 0 {
                    last = None;
                    (Shape::Box, BOX + 2.0 * BOX_SIDE)
                } else {
                    if let Some(last) = last.replace(id) {
                        x += self.font.kern_unscaled(last, id) / em;
                    }
                    (Shape::Glyph(id), self.font.h_advance_unscaled(id) / em)
                };
                let from = x;
                middle = from + self.middle(id);
                x += width + self.tracking;
                Some((at, shape, from, x))
            })
    }

    /// The middle of a glyph's ink, in ems from where it stands.
    fn middle(&self, id: GlyphId) -> f32 {
        let outline = self.font.outline(id);
        outline.map_or(0.0, |o| (o.bounds.min.x + o.bounds.max.x) / 2.0 / self.em())
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        self.lay(text).last().map_or(0.0, |(.., end)| end) * size
    }

    /// How tall a capital letter is.
    fn capital(&self, size: f32) -> f32 {
        0.675 * size
    }

    /// The size at which `text` fits the picture's width, within limits.
    fn size_for(&self, text: &str, largest: f32, smallest: f32) -> f32 {
        (PANEL_WIDTH as f32 / self.width(text, 1.0))
            .min(largest)
            .max(smallest)
    }

    /// `text` and `rest`, with an ellipsis for the end of `text` if they are wider than `room`.
    fn cut(&self, text: &str, rest: &str, size: f32, room: f32) -> String {
        let whole = format!("{text}{rest}");
        if self.width(&whole, size) <= room {
            return whole;
        }
        let rest = format!("…{rest}");
        let room = (room - self.width(&rest, size)) / size;
        let end = self
            .lay(text)
            .find(|&(.., end)| end > room)
            .map_or(text.len(), |(at, ..)| at);
        format!("{}{rest}", text[..end].trim_end())
    }
}

struct Canvas(Vec<u8>);

impl Canvas {
    fn new() -> Canvas {
        Canvas(BACKGROUND.repeat((WIDTH * HEIGHT) as usize))
    }

    /// Mixes `colour` into a pixel; those outside do not exist.
    fn blend(&mut self, x: i32, y: i32, colour: Colour, amount: f32) {
        if !(0..WIDTH).contains(&x) || !(0..HEIGHT).contains(&y) {
            return;
        }
        let at = (y * WIDTH + x) as usize * 3;
        for (old, new) in self.0[at..at + 3].iter_mut().zip(colour) {
            let mixed = f32::from(*old) + (f32::from(new) - f32::from(*old)) * amount.min(1.0);
            *old = mixed.round() as u8;
        }
    }

    /// Fills a rectangle inside the canvas.
    fn fill(&mut self, x: i32, y: i32, width: i32, height: i32, colour: Colour) {
        for y in y..y + height {
            let from = (y * WIDTH + x) as usize * 3;
            let row = &mut self.0[from..from + width as usize * 3];
            row.as_chunks_mut().0.fill(colour);
        }
    }

    /// Writes `text` with the ink of its first character at `x`.
    fn text(&mut self, face: &Face, size: f32, x: i32, baseline: i32, colour: Colour, text: &str) {
        let scale = PxScale::from(size * face.font.height_unscaled() / face.em());
        let space = match face.lay(text).next() {
            Some((_, Shape::Glyph(id), ..)) => face.font.h_side_bearing_unscaled(id) / face.em(),
            Some((_, Shape::Box, ..)) => BOX_SIDE,
            None => return,
        };
        for (_, shape, from, _) in face.lay(text) {
            let from = x as f32 + (from - space) * size;
            match shape {
                Shape::Glyph(id) => {
                    let glyph = id.with_scale_and_position(scale, point(from, baseline as f32));
                    // A space has no outline.
                    let Some(outline) = face.font.outline_glyph(glyph) else {
                        continue;
                    };
                    let corner = outline.px_bounds().min;
                    outline.draw(|x, y, amount| {
                        let (x, y) = (corner.x as i32 + x as i32, corner.y as i32 + y as i32);
                        self.blend(x, y, colour, amount);
                    });
                }
                Shape::Box => {
                    let left = (from + BOX_SIDE * size).round() as i32;
                    let (width, height) = ((BOX * size) as i32, face.capital(size) as i32);
                    let line = (size / 14.0).round().max(1.0) as i32;
                    let top = baseline - height;
                    self.fill(left, top, width, line, colour);
                    self.fill(left, baseline - line, width, line, colour);
                    self.fill(left, top, line, height, colour);
                    self.fill(left + width - line, top, line, height, colour);
                }
            }
        }
    }

    /// The match itself, on whole pixels: cells may differ by one pixel, but none is blurred.
    fn film(&mut self, film: &Film, top: i32, side: usize, colour: impl Fn(usize) -> Colour) {
        self.fill(LEFT, top, PANEL_WIDTH, PANEL_HEIGHT, PANEL);
        let picture = &film.picture;
        let (columns, rows) = (picture.columns as i32, picture.rows as i32);
        for (cell, &owner) in picture.owners().iter().enumerate() {
            let Some(who) = usize::from(owner).checked_sub(1) else {
                continue;
            };
            let (row, column) = (cell as i32 / columns, cell as i32 % columns);
            let left = column * PANEL_WIDTH / columns;
            let right = (column + 1) * PANEL_WIDTH / columns;
            let upper = row * PANEL_HEIGHT / rows;
            let lower = (row + 1) * PANEL_HEIGHT / rows;
            let (down, height) = mark(lower - upper, who == side);
            self.fill(
                LEFT + left,
                top + upper + down,
                right - left,
                height,
                colour(who),
            );
        }
    }

    fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::High);
        encoder.set_filter(png::Filter::NoFilter);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&self.0))
            .expect("memory takes every byte");
        out
    }
}

#[cfg(test)]
mod tests {
    use segfight_core::{Fighter, Setup, rulesets};

    use super::*;

    #[test]
    fn the_png_shows_both_fighters_where_the_film_does() {
        let sources = [
            "add #4, 3\n mov 2, @2\n jmp -2\n dat 0, 0",
            "spl 1\n spl 1\n spl @0, >2000\n mov }-1, >-1\n mov }-2, >-2\n jmp -3, <300",
        ];
        let fighters = sources
            .map(|source| Fighter {
                name: "\u{7}鉄 Ünï".into(),
                player: String::new(),
                source: source.into(),
            })
            .into();
        let rules = rulesets::classic();
        let record = Record::new(rules, fighters, Setup::random(rules, 2, 3)).unwrap();
        let film = Film::of(&record).unwrap();
        assert_eq!((film.picture.columns, film.picture.rows), (500, 200));

        for side in 0..2 {
            let png = draw(&film, side);
            let mut reader = png::Decoder::new(std::io::Cursor::new(png))
                .read_info()
                .unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            let info = reader.next_frame(&mut pixels).unwrap();
            assert_eq!((info.width, info.height), (1600, 1000));
            let pixel = |x: usize, y: usize| &pixels[(y * 1600 + x) * 3..][..3];

            // The panel is where the left margin's neighbour stops being background for good.
            let top = (0..1000)
                .find(|&y| (50..1550).all(|x| pixel(x, y) != BACKGROUND))
                .unwrap();
            let mut seen = [0; 3];
            for (cell, owner) in film.picture.owners().into_iter().enumerate() {
                let (x, y) = (50 + cell % 500 * 3 + 1, top + cell / 500 * 3);
                let (first, last) = match usize::from(owner) {
                    0 => (PANEL, PANEL),
                    owner if owner - 1 == side => (FIGHTERS[0], FIGHTERS[0]),
                    _ => (FIGHTERS[1], PANEL),
                };
                assert_eq!(pixel(x, y), first, "side {side}, cell {cell}");
                assert_eq!(pixel(x, y + 2), last, "side {side}, cell {cell}");
                seen[usize::from(owner)] += 1;
            }
            assert!(seen.iter().all(|&cells| cells > 100), "{seen:?}");
        }
    }
}
