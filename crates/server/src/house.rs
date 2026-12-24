//! The ladder's own warriors. Their sources are in the core crate.

use rusqlite::{Connection, OptionalExtension, params};
use segfight_core::{Rules, assemble};

use crate::settings::House;

/// Enters every house warrior that assembles under a season's rules, replaces those whose source
/// has changed since, and takes out those that no longer belong. Their names tell them apart.
pub fn enter(
    conn: &Connection,
    sources: House,
    season: i64,
    rules: &Rules,
    now: i64,
) -> rusqlite::Result<()> {
    let mut old: Vec<i64> = conn
        .prepare(
            "SELECT id FROM warriors WHERE season_id = ?1 AND active = 1 AND house IS NOT NULL",
        )?
        .query_map([season], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let mut new = Vec::new();
    for source in sources {
        let Ok(warrior) = assemble(source, rules) else {
            continue;
        };
        let same: Option<i64> = conn
            .query_row(
                "SELECT id FROM warriors
                 WHERE season_id = ?1 AND active = 1 AND house = ?2 AND source = ?3",
                params![season, warrior.name, source],
                |row| row.get(0),
            )
            .optional()?;
        match same {
            Some(id) => old.retain(|&other| other != id),
            None => new.push((warrior, source)),
        }
    }
    for id in old {
        conn.execute("UPDATE warriors SET active = 0 WHERE id = ?1", [id])?;
    }
    for (warrior, source) in new {
        conn.execute(
            "INSERT INTO warriors (season_id, house, submitted_at, name, strategy, source)
             VALUES (?1, ?2, ?3, ?2, ?4, ?5)",
            params![season, warrior.name, now, warrior.strategy, source],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use segfight_core::{house, rulesets};

    use super::*;
    use crate::{names, seasons};

    #[test]
    fn a_changed_source_replaces_the_earlier_version() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::upgrade(&mut conn, "".as_ref(), 0).unwrap();
        seasons::start(&mut conn, &[], 0).unwrap();
        let entered = |conn: &Connection| -> Vec<(i64, String)> {
            conn.prepare(
                "SELECT id, source FROM warriors WHERE season_id = 1 AND active = 1 ORDER BY id",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
        };
        let rules = rulesets::classic();
        const ONE: &str = ";name One\nmov 0, 1";
        const TWO: &str = ";name Two\nmov 0, 1";
        enter(&conn, &[ONE, TWO], 1, rules, 5).unwrap();
        let before = entered(&conn);
        assert_eq!(before.len(), 2);
        enter(&conn, &[ONE, TWO], 1, rules, 6).unwrap();
        assert_eq!(entered(&conn), before);

        const CHANGED: &str = ";name Two\nmov 0, 2";
        enter(&conn, &[ONE, CHANGED, ";name Three\nnonsense"], 1, rules, 7).unwrap();
        let after = entered(&conn);
        assert_eq!(after[0], before[0]);
        assert_eq!(after[1].1, CHANGED);
        assert!(after.len() == 2 && after[1].0 > before[1].0);
    }

    #[test]
    fn the_sources_can_be_told_apart() {
        let mut seen = std::collections::HashSet::new();
        for source in house::SOURCES {
            let warrior = assemble(source, rulesets::experimental()).unwrap();
            assert_eq!(names::check(&warrior.name), Ok(&*warrior.name));
            assert!(seen.insert(warrior.name));
        }
    }

    #[test]
    fn the_real_ones_enter_every_season_they_fit() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::upgrade(&mut conn, "".as_ref(), 0).unwrap();
        seasons::start(&mut conn, house::SOURCES, 0).unwrap();
        for now in 1..rulesets::weekly().len() {
            seasons::change_week(&conn, house::SOURCES, now as i64).unwrap();
        }
        let all = seasons::all(&conn).unwrap();
        assert_eq!(all.len(), 2 + rulesets::weekly().len());
        for season in all {
            let fits = |source: &&&str| assemble(source, &season.rules).is_ok();
            let expected = house::SOURCES.iter().filter(fits).count();
            let entered: usize = conn
                .query_row(
                    "SELECT count(*) FROM warriors WHERE season_id = ?1 AND active = 1",
                    [season.id],
                    |row| row.get::<_, u32>(0),
                )
                .unwrap() as usize;
            assert_eq!(entered, expected, "{}", season.rules.name);
        }
    }
}
