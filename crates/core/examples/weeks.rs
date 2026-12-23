//! How the house warriors do under every ruleset, to judge new ones:
//! `cargo run --release -p segfight-core --example weeks`.

use std::time::Instant;

use segfight_core::{Match, Setup, assemble, house, rulesets};

const MATCHES: u64 = 1500;

fn main() {
    println!("ruleset              legal  no winner  usual end  ms a match  best");
    for rules in rulesets::all() {
        let warriors: Vec<_> = house::SOURCES
            .iter()
            .filter_map(|source| assemble(source, rules).ok())
            .collect();
        let size = warriors.len().min(rules.fighters as usize);
        let (mut wins, mut played) = (vec![0_u64; warriors.len()], vec![0_u64; warriors.len()]);
        let (mut undecided, mut ends) = (0, Vec::new());
        let begun = Instant::now();
        for seed in 0..MATCHES {
            // Every group of neighbours at every distance, in turn.
            let mut chosen: Vec<usize> = Vec::new();
            let step = 1 + seed as usize / warriors.len();
            let mut next = seed as usize;
            while chosen.len() < size {
                while chosen.contains(&(next % warriors.len())) {
                    next += 1;
                }
                chosen.push(next % warriors.len());
                next += step;
            }
            let group: Vec<_> = chosen.iter().map(|&who| &warriors[who]).collect();
            let mut game = Match::new(rules, &group, &Setup::random(rules, size, seed));
            game.run();
            ends.push(game.turn());
            for &who in &chosen {
                played[who] += 1;
            }
            match game.winner() {
                Some(place) => wins[chosen[place]] += 1,
                None => undecided += 1,
            }
        }
        let time = begun.elapsed().as_secs_f64() * 1000.0 / MATCHES as f64;
        ends.sort_unstable();
        let best = (0..warriors.len())
            .max_by_key(|&who| wins[who] * 1000 / played[who].max(1))
            .expect("some warrior is legal");
        println!(
            "{:<20} {:>5} {:>9}% {:>10} {:>11.2}  {} {}%",
            rules.id,
            warriors.len(),
            undecided * 100 / MATCHES,
            ends[ends.len() / 2],
            time,
            warriors[best].name,
            wins[best] * 100 / played[best].max(1),
        );
    }
}
