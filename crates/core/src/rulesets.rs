//! The rulesets Segfight comes with.

use std::sync::LazyLock;

use crate::rules::Rules;

macro_rules! ruleset {
    ($file:literal) => {
        include_str!(concat!("../rulesets/", $file, ".json"))
    };
}

const CLASSIC: &str = ruleset!("classic");
const EXPERIMENTAL: &str = ruleset!("experimental");
/// One a week, in this order, then from the top again.
const WEEKLY: &[&str] = &[
    ruleset!("weekly/01-no-splitting"),
    ruleset!("weekly/02-tiny"),
    ruleset!("weekly/03-four-corners"),
    ruleset!("weekly/04-ten-lines"),
    ruleset!("weekly/05-short-fuse"),
    ruleset!("weekly/06-no-sums"),
    ruleset!("weekly/07-wide-open"),
    ruleset!("weekly/08-eight-hands"),
    ruleset!("weekly/09-nano"),
    ruleset!("weekly/10-no-moving"),
    ruleset!("weekly/11-ten-in-a-room"),
    ruleset!("weekly/12-no-jumping"),
    ruleset!("weekly/13-odd-room"),
    ruleset!("weekly/14-small-crowd"),
];

fn read(text: &str) -> Rules {
    serde_json::from_str(text).expect("a built-in ruleset is valid; a test reads them all")
}

/// The permanent ladder's rules.
pub fn classic() -> &'static Rules {
    static RULES: LazyLock<Rules> = LazyLock::new(|| read(CLASSIC));
    &RULES
}

/// The rules that allow the instructions Segfight invented.
pub fn experimental() -> &'static Rules {
    static RULES: LazyLock<Rules> = LazyLock::new(|| read(EXPERIMENTAL));
    &RULES
}

/// The weekly rulesets in the order they are played.
pub fn weekly() -> &'static [Rules] {
    static RULES: LazyLock<Vec<Rules>> =
        LazyLock::new(|| WEEKLY.iter().copied().map(read).collect());
    &RULES
}

/// Every built-in ruleset.
pub fn all() -> impl Iterator<Item = &'static Rules> {
    [classic(), experimental()].into_iter().chain(weekly())
}

/// The built-in ruleset called `id`.
pub fn find(id: &str) -> Option<&'static Rules> {
    all().find(|rules| rules.id == id)
}
