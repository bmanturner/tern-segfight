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
/// One a week, in this order, then from the top again. Add new ones at the end: `--example weeks`
/// plays them with the house warriors, and `pmars-check rulesets --record` compares them with pMARS.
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
    ruleset!("weekly/15-swap-meet"),
    ruleset!("weekly/16-quick-draw"),
    ruleset!("weekly/17-third-wheel"),
    ruleset!("weekly/18-bodyguard"),
    ruleset!("weekly/19-two-hands"),
    ruleset!("weekly/20-big-sky"),
    ruleset!("weekly/21-no-comparing"),
    ruleset!("weekly/22-haiku"),
    ruleset!("weekly/23-grudge"),
    ruleset!("weekly/24-thimble"),
    ruleset!("weekly/25-no-countdown"),
    ruleset!("weekly/26-elevator"),
    ruleset!("weekly/27-toy-box"),
    ruleset!("weekly/28-power-of-two"),
    ruleset!("weekly/29-marathon"),
    ruleset!("weekly/30-whole-novel"),
    ruleset!("weekly/31-lone-guard"),
    ruleset!("weekly/32-loose-change"),
    ruleset!("weekly/33-half-price"),
    ruleset!("weekly/34-studio-flat"),
    ruleset!("weekly/35-face-to-face"),
    ruleset!("weekly/36-barter"),
    ruleset!("weekly/37-short-leash"),
    ruleset!("weekly/38-rush-hour"),
    ruleset!("weekly/39-no-questions"),
    ruleset!("weekly/40-paranoia"),
    ruleset!("weekly/41-prime-time"),
    ruleset!("weekly/42-the-answer"),
    ruleset!("weekly/43-times-table"),
    ruleset!("weekly/44-group-insurance"),
    ruleset!("weekly/45-coat-pocket"),
    ruleset!("weekly/46-statues"),
    ruleset!("weekly/47-overstaffed"),
    ruleset!("weekly/48-double-wide"),
    ruleset!("weekly/49-twelve-bars"),
    ruleset!("weekly/50-three-body-problem"),
    ruleset!("weekly/51-phone-box"),
    ruleset!("weekly/52-everything-at-once"),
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
