//! One season in the scheduler's memory: who takes part, what they scored and who plays next.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use segfight_core::{Rules, Warrior};

use crate::rating::{self, Score};

/// Matches every pair plays under rules for two.
const PAIR_MATCHES: u32 = 10;
/// Opponents a warrior plays under rules for two, if there are that many.
const OPPONENTS: usize = 60;
/// Matches every warrior plays under rules for more.
const CROWD_MATCHES: u32 = 100;

pub struct Entry {
    pub id: i64,
    pub warrior: Arc<Warrior>,
    pub standing: Standing,
    /// Different opponents so far.
    met: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Standing {
    pub rating: f64,
    pub wins: u32,
    pub losses: u32,
    pub ties: u32,
    pub to_play: u32,
}

/// What two warriors did against each other; the older one comes first in the arrays.
#[derive(Default)]
struct Pair {
    matches: u32,
    /// Two for a win, one for a tie.
    points: [u32; 2],
    /// How often each ran first; only counted under rules for two.
    first: [u32; 2],
}

/// Matches to play next: `matches` times the same warriors.
pub struct Job {
    /// Places in [`Table::entries`].
    pub fighters: Vec<usize>,
    /// For each match the slot that runs first, or `None` to leave it to chance.
    pub first: Vec<Option<usize>>,
}

pub struct Table {
    /// Whether a match has two warriors, so that everybody can play everybody.
    duels: bool,
    /// Warriors in a match.
    group: usize,
    /// Oldest first.
    pub entries: Vec<Entry>,
    pairs: HashMap<(usize, usize), Pair>,
    /// Pairs, newer warrior first, that have played some of their matches but not all.
    unfinished: BTreeSet<(usize, usize)>,
}

impl Table {
    /// A table without results. `warriors` come oldest first.
    pub fn new(rules: &Rules, warriors: Vec<(i64, Arc<Warrior>)>) -> Table {
        let entries: Vec<Entry> = warriors
            .into_iter()
            .map(|(id, warrior)| Entry {
                id,
                warrior,
                standing: Standing {
                    rating: rating::START,
                    wins: 0,
                    losses: 0,
                    ties: 0,
                    to_play: 0,
                },
                met: 0,
            })
            .collect();
        Table {
            duels: rules.fighters == 2,
            group: entries.len().min(rules.fighters as usize),
            entries,
            pairs: HashMap::new(),
            unfinished: BTreeSet::new(),
        }
    }

    /// The place of a warrior that takes part.
    pub fn place(&self, id: i64) -> Option<usize> {
        self.entries
            .binary_search_by_key(&id, |entry| entry.id)
            .ok()
    }

    /// Counts a match. `deaths` are the turns the fighters died in, 0 for those still running.
    pub fn add(&mut self, fighters: &[usize], first: usize, deaths: &[u32]) {
        let alive = deaths.iter().filter(|&&death| death == 0).count();
        for (&fighter, &death) in fighters.iter().zip(deaths) {
            let standing = &mut self.entries[fighter].standing;
            match (death, alive) {
                (0, 1) => standing.wins += 1,
                (0, _) => standing.ties += 1,
                _ => standing.losses += 1,
            }
        }
        let lasted = |slot: usize| {
            if deaths[slot] == 0 {
                u32::MAX
            } else {
                deaths[slot]
            }
        };
        for one in 0..fighters.len() {
            for two in one + 1..fighters.len() {
                let (old, new) = if fighters[one] < fighters[two] {
                    (one, two)
                } else {
                    (two, one)
                };
                let key = (fighters[old], fighters[new]);
                let pair = self.pairs.entry(key).or_default();
                if pair.matches == 0 {
                    self.entries[key.0].met += 1;
                    self.entries[key.1].met += 1;
                }
                pair.matches += 1;
                match lasted(old).cmp(&lasted(new)) {
                    std::cmp::Ordering::Greater => pair.points[0] += 2,
                    std::cmp::Ordering::Less => pair.points[1] += 2,
                    std::cmp::Ordering::Equal => pair.points = pair.points.map(|p| p + 1),
                }
                if self.duels {
                    pair.first[usize::from(first == new)] += 1;
                    if pair.matches < PAIR_MATCHES {
                        self.unfinished.insert((key.1, key.0));
                    } else {
                        self.unfinished.remove(&(key.1, key.0));
                    }
                }
            }
        }
    }

    /// The place of the newest warrior that has matches to play.
    fn waiting(&self) -> Option<usize> {
        if self.entries.len() < 2 {
            return None;
        }
        let unfinished = self.unfinished.last().map(|&(newer, _)| newer);
        let short = self.entries.iter().rposition(|entry| {
            if self.duels {
                entry.met < self.opponents()
            } else {
                matches(entry) < CROWD_MATCHES
            }
        });
        unfinished.max(short)
    }

    /// The id of the newest warrior that has matches to play.
    pub fn newest_waiting(&self) -> Option<i64> {
        self.waiting().map(|place| self.entries[place].id)
    }

    /// How many opponents each warrior meets under rules for two.
    fn opponents(&self) -> usize {
        OPPONENTS.min(self.entries.len() - 1)
    }

    /// What to play next, if anything is left.
    pub fn next_job(&self) -> Option<Job> {
        let newest = self.waiting()?;
        if !self.duels {
            return Some(Job {
                fighters: self.gather(newest),
                first: vec![None],
            });
        }
        let (newer, older) = match self.unfinished.last() {
            Some(&pair) if pair.0 == newest => pair,
            _ => {
                let opponent = self.new_opponent(newest);
                (newest.max(opponent), newest.min(opponent))
            }
        };
        let mut first = self
            .pairs
            .get(&(older, newer))
            .map_or([0, 0], |pair| pair.first);
        let left = PAIR_MATCHES - first[0] - first[1];
        let order = (0..left).map(|_| {
            let slot = usize::from(first[0] > first[1]);
            first[slot] += 1;
            Some(slot)
        });
        Some(Job {
            first: order.collect(),
            fighters: vec![older, newer],
        })
    }

    /// Somebody `who` has not met: by turns the one nearest in rating and anybody. There must be
    /// one.
    fn new_opponent(&self, who: usize) -> usize {
        let strangers = (0..self.entries.len()).filter(|&other| {
            other != who && !self.pairs.contains_key(&(who.min(other), who.max(other)))
        });
        if self.entries[who].met.is_multiple_of(2) {
            let rating = |place: usize| self.entries[place].standing.rating;
            strangers
                .min_by(|&a, &b| {
                    let far = |place| (rating(place) - rating(who)).abs();
                    far(a).total_cmp(&far(b))
                })
                .expect("a waiting warrior has somebody left to meet")
        } else {
            let strangers: Vec<usize> = strangers.collect();
            strangers[random_below(strangers.len())]
        }
    }

    /// A group around `who`, each time adding the warrior the group has met least.
    fn gather(&self, who: usize) -> Vec<usize> {
        let count = self.entries.len();
        let mut group = vec![who];
        while group.len() < self.group {
            // Starting at a random place settles ties at random.
            let start = random_below(count);
            let next = (0..count)
                .map(|i| (start + i) % count)
                .filter(|place| !group.contains(place))
                .min_by_key(|&place| {
                    let met = |&other: &usize| {
                        self.pairs
                            .get(&(place.min(other), place.max(other)))
                            .map_or(0, |pair| pair.matches)
                    };
                    group.iter().map(met).sum::<u32>()
                })
                .expect("a group is no larger than the table");
            group.push(next);
        }
        group
    }

    /// Works out the ratings and how much is left to play.
    pub fn rate(&mut self) {
        let mut pairs: Vec<_> = self.pairs.iter().collect();
        // Adding up in one fixed order gives the same ratings to the last digit.
        pairs.sort_unstable_by_key(|&(&key, _)| key);
        let scores: Vec<Score> = pairs
            .into_iter()
            .map(|(&(a, b), pair)| Score {
                a,
                b,
                for_a: f64::from(pair.points[0]) / 2.0,
                for_b: f64::from(pair.points[1]) / 2.0,
            })
            .collect();
        let ratings = rating::fit(self.entries.len(), &scores);
        let alone = self.entries.len() < 2;
        let opponents = if alone { 0 } else { self.opponents() };
        for (entry, rating) in self.entries.iter_mut().zip(ratings) {
            entry.standing.rating = rating;
            entry.standing.to_play = if alone {
                0
            } else if self.duels {
                opponents.saturating_sub(entry.met) as u32 * PAIR_MATCHES
            } else {
                CROWD_MATCHES.saturating_sub(matches(entry))
            };
        }
        for &(newer, older) in &self.unfinished {
            let left = PAIR_MATCHES - self.pairs[&(older, newer)].matches;
            self.entries[newer].standing.to_play += left;
            self.entries[older].standing.to_play += left;
        }
    }
}

/// How many matches a warrior that joins `others` has ahead of it.
pub fn ahead(rules: &Rules, others: usize) -> u32 {
    match (others, rules.fighters) {
        (0, _) => 0,
        (_, 2) => others.min(OPPONENTS) as u32 * PAIR_MATCHES,
        _ => CROWD_MATCHES,
    }
}

fn matches(entry: &Entry) -> u32 {
    entry.standing.wins + entry.standing.losses + entry.standing.ties
}

fn random_below(limit: usize) -> usize {
    (random() % limit as u64) as usize
}

pub fn random() -> u64 {
    getrandom::u64().expect("the system has random numbers")
}

#[cfg(test)]
mod tests {
    use segfight_core::{assemble, rulesets};

    use super::*;

    fn table(rules: &Rules, count: usize) -> Table {
        let warrior = Arc::new(assemble("dat 0, 0", rules).unwrap());
        Table::new(
            rules,
            (0..count)
                .map(|i| (i as i64 * 3 + 1, warrior.clone()))
                .collect(),
        )
    }

    /// Plays everything, with the older of any two warriors dying first.
    fn play_all(table: &mut Table) -> Vec<Vec<usize>> {
        let mut played = Vec::new();
        while let Some(job) = table.next_job() {
            let deaths: Vec<u32> = job
                .fighters
                .iter()
                .map(|&place| {
                    if place + 1 == table.entries.len() {
                        0
                    } else {
                        place as u32 + 1
                    }
                })
                .collect();
            for first in job.first {
                table.add(&job.fighters, first.unwrap_or(0), &deaths);
                played.push(job.fighters.clone());
            }
        }
        table.rate();
        played
    }

    #[test]
    fn every_pair_plays_ten_matches_and_runs_first_in_half() {
        for count in [2, 3, 20, 61] {
            let mut table = table(rulesets::classic(), count);
            let played = play_all(&mut table);
            assert_eq!(played.len(), count * (count - 1) / 2 * 10);
            assert_eq!(table.pairs.len(), count * (count - 1) / 2);
            for pair in table.pairs.values() {
                assert_eq!((pair.matches, pair.first), (10, [5, 5]));
            }
            assert!(
                table
                    .entries
                    .iter()
                    .all(|entry| entry.standing.to_play == 0)
            );
            assert!(
                table
                    .entries
                    .is_sorted_by(|a, b| a.standing.rating < b.standing.rating)
            );
        }
    }

    #[test]
    fn large_ladders_play_sixty_opponents_each() {
        let mut table = table(rulesets::classic(), 90);
        play_all(&mut table);
        assert!(table.pairs.len() < 90 * 89 / 2);
        for entry in &table.entries {
            assert!(entry.met >= 60);
            assert_eq!(entry.standing.to_play, 0);
        }
        assert!(table.pairs.values().all(|pair| pair.first == [5, 5]));
    }

    #[test]
    fn half_the_opponents_are_the_nearest_in_rating() {
        let mut table = table(rulesets::classic(), 200);
        for (place, entry) in table.entries.iter_mut().enumerate() {
            entry.standing.rating = 1000.0 + place as f64;
        }
        table.entries[199].standing.rating = 1100.2;
        for _ in 0..60 {
            let job = table.next_job().unwrap();
            assert_eq!(job.fighters[1], 199);
            for first in job.first {
                table.add(&job.fighters, first.unwrap(), &[0, 0]);
            }
        }
        // Whatever the other 30 were, the nearest strangers were at most 60 places around it.
        let near = (39..162)
            .filter(|&place| table.pairs.contains_key(&(place, 199)))
            .count();
        assert!((30..60).contains(&near), "{near}");
        assert_eq!(table.entries[199].met, 60);
    }

    #[test]
    fn crowds_play_a_hundred_matches_each_and_mix() {
        let rules = rulesets::weekly()
            .iter()
            .find(|rules| rules.fighters > 4)
            .unwrap();
        for count in [2, 5, 25] {
            let mut table = table(rules, count);
            let played = play_all(&mut table);
            let size = count.min(rules.fighters as usize);
            for group in played {
                let different: BTreeSet<_> = group.iter().collect();
                assert_eq!((group.len(), different.len()), (size, size));
            }
            for entry in &table.entries {
                assert!(matches(entry) >= 100);
                assert_eq!((entry.met, entry.standing.to_play), (count - 1, 0));
            }
        }
    }

    #[test]
    fn one_warrior_alone_plays_nothing() {
        for rules in rulesets::weekly() {
            for count in [0, 1] {
                let mut table = table(rules, count);
                table.rate();
                assert!(table.next_job().is_none());
                assert!(
                    table
                        .entries
                        .iter()
                        .all(|entry| entry.standing.to_play == 0)
                );
            }
        }
    }

    #[test]
    fn whole_matches_and_pairs_are_scored() {
        let mut table = table(
            rulesets::weekly().iter().find(|r| r.fighters == 4).unwrap(),
            4,
        );
        // 0 and 1 die together, 2 later, 3 lives.
        table.add(&[2, 0, 3, 1], 0, &[9, 5, 0, 5]);
        // Two live to the end.
        table.add(&[0, 1, 2, 3], 0, &[0, 0, 7, 8]);
        let tally = |place: usize| {
            let s = table.entries[place].standing;
            (s.wins, s.losses, s.ties)
        };
        assert_eq!(
            [tally(0), tally(1), tally(2), tally(3)],
            [(0, 1, 1), (0, 1, 1), (0, 2, 0), (1, 1, 0)]
        );
        assert_eq!(table.pairs[&(0, 1)].points, [2, 2]);
        assert_eq!(table.pairs[&(0, 2)].points, [2, 2]);
        assert_eq!(table.pairs[&(2, 3)].points, [0, 4]);
        assert_eq!(table.pairs[&(1, 3)].points, [2, 2]);
    }

    #[test]
    fn the_order_of_play_does_not_matter() {
        let rules = rulesets::classic();
        let mut results = Vec::new();
        for a in 0..12_usize {
            for b in a + 1..12 {
                for n in 0..10_usize {
                    let deaths = match (a * 5 + b * 3 + n * n) % 4 {
                        0 => [0, 9],
                        1 => [0, 0],
                        _ => [4, 0],
                    };
                    results.push((vec![a, b], n % 2, deaths));
                }
            }
        }
        let rated = |order: &[(Vec<usize>, usize, [u32; 2])]| {
            let mut table = table(rules, 12);
            for (fighters, first, deaths) in order {
                table.add(fighters, *first, deaths);
            }
            table.rate();
            table
                .entries
                .iter()
                .map(|entry| entry.standing.rating.to_bits())
                .collect::<Vec<_>>()
        };
        let forwards = rated(&results);
        results.reverse();
        assert_eq!(rated(&results), forwards);
        results.sort_by_key(|(fighters, first, deaths)| (deaths[0], *first, fighters[1]));
        assert_eq!(rated(&results), forwards);
    }
}
