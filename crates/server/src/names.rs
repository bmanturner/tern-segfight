//! What players may call things. Names and sources end up in other people's terminals.

/// The most characters a warrior's name may have.
const MAX_NAME: usize = 40;

/// Tidies a name, or says what is wrong with it.
pub fn check(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(format!("A name needs 1 to {MAX_NAME} characters."));
    }
    match name
        .chars()
        .find(|&c| unseen(c) || (c.is_whitespace() && c != ' '))
    {
        Some(c) => Err(format!(
            "A name cannot contain the character U+{:04X}.",
            c as u32
        )),
        None => Ok(name),
    }
}

/// The first character in `source` that a reader would not see, and its line.
pub fn unseen_in_source(source: &str) -> Option<(u32, char)> {
    let mut line = 1;
    for c in source.chars() {
        match c {
            '\n' => line += 1,
            '\t' | '\r' => {}
            c if unseen(c) => return Some((line, c)),
            _ => {}
        }
    }
    None
}

/// Characters that show nothing, change the direction of the text or mean something to a terminal.
fn unseen(c: char) -> bool {
    c.is_control()
        || (c as u32) & 0xfffe == 0xfffe
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
            | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}'
            | '\u{e000}'..='\u{f8ff}' | '\u{fdd0}'..='\u{fdef}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{110bd}' | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{10ffff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_what_they_look_like() {
        assert_eq!(check("  Paper Tiger 2 "), Ok("Paper Tiger 2"));
        assert_eq!(check("Дворник 掃除機 🦀"), Ok("Дворник 掃除機 🦀"));
        assert!(check(&"é".repeat(40)).is_ok());
        for bad in ["", "   ", &"é".repeat(41)] {
            assert!(check(bad).is_err(), "{bad:?}");
        }
        for c in "\0\n\t\x1b\x7f\u{9b}\u{a0}\u{200b}\u{200d}\u{202e}\u{2066}\u{2800}\u{3000}\u{3164}\u{feff}\u{e0041}".chars() {
            assert!(check(&format!("a{c}b")).is_err(), "{c:?}");
        }
    }

    #[test]
    fn unseen_characters_in_a_source_are_found_with_their_line() {
        assert_eq!(unseen_in_source("mov 0, 1\r\n\tdat 0 ; naïve"), None);
        assert_eq!(
            unseen_in_source("mov 0, 1\n;\u{1b}[2J"),
            Some((2, '\u{1b}'))
        );
        assert_eq!(unseen_in_source("\n\n; \u{202e}dat"), Some((3, '\u{202e}')));
    }
}
