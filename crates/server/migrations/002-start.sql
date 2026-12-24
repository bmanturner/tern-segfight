CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE players (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    github_id INTEGER UNIQUE, -- none for test accounts and deleted players
    name TEXT NOT NULL,
    test INTEGER NOT NULL DEFAULT 0,
    name_hidden INTEGER NOT NULL DEFAULT 0,
    blocked INTEGER NOT NULL DEFAULT 0,
    -- HMAC of a deleted player's GitHub id: for good if blocked, otherwise until they may return.
    github_key BLOB UNIQUE,
    created_at INTEGER NOT NULL,
    deleted_at INTEGER
) STRICT;

CREATE TABLE tokens (
    hash BLOB PRIMARY KEY, -- SHA-256
    player_id INTEGER NOT NULL REFERENCES players (id) ON DELETE CASCADE,
    used_at INTEGER NOT NULL -- to the hour
) STRICT, WITHOUT ROWID;
CREATE INDEX tokens_player ON tokens (player_id);

CREATE TABLE seasons (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    ladder TEXT NOT NULL CHECK (ladder IN ('classic', 'experimental', 'weekly')),
    rules TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    ends_at INTEGER, -- when it should end
    closed_at INTEGER, -- when submissions stopped
    frozen_at INTEGER, -- when its standings became final
    pruned INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE UNIQUE INDEX seasons_open ON seasons (ladder) WHERE closed_at IS NULL;

CREATE TABLE warriors (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    season_id INTEGER NOT NULL REFERENCES seasons (id),
    player_id INTEGER REFERENCES players (id),
    house TEXT, -- the name of a house warrior, which tells it from the others
    submitted_at INTEGER NOT NULL,
    active INTEGER NOT NULL DEFAULT 1, -- 0 once replaced
    hidden INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL,
    strategy TEXT NOT NULL,
    source TEXT NOT NULL,
    CHECK ((player_id IS NULL) <> (house IS NULL))
) STRICT;
CREATE INDEX warriors_season ON warriors (season_id, active);
CREATE INDEX warriors_player ON warriors (player_id, submitted_at);
CREATE UNIQUE INDEX warriors_one_each ON warriors (season_id, player_id) WHERE active = 1;
CREATE UNIQUE INDEX warriors_one_house ON warriors (season_id, house) WHERE active = 1;

CREATE TABLE matches (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    season_id INTEGER NOT NULL REFERENCES seasons (id),
    engine INTEGER NOT NULL,
    first INTEGER NOT NULL, -- slot of the warrior that ran first
    turns INTEGER NOT NULL,
    fingerprint INTEGER NOT NULL,
    played_at INTEGER NOT NULL
) STRICT;
CREATE INDEX matches_season ON matches (season_id);

CREATE TABLE fighters (
    match_id INTEGER NOT NULL REFERENCES matches (id) ON DELETE CASCADE,
    slot INTEGER NOT NULL,
    warrior_id INTEGER NOT NULL REFERENCES warriors (id),
    position INTEGER NOT NULL,
    death INTEGER NOT NULL, -- the turn it died in, 0 if it was still running
    PRIMARY KEY (match_id, slot)
) STRICT, WITHOUT ROWID;
CREATE INDEX fighters_warrior ON fighters (warrior_id, match_id);

-- Worked out from the matches; only the scheduler writes it while a season runs.
CREATE TABLE ratings (
    warrior_id INTEGER PRIMARY KEY REFERENCES warriors (id) ON DELETE CASCADE,
    rating REAL NOT NULL,
    wins INTEGER NOT NULL,
    losses INTEGER NOT NULL,
    ties INTEGER NOT NULL,
    to_play INTEGER NOT NULL
) STRICT;

CREATE TABLE final_standings (
    season_id INTEGER NOT NULL REFERENCES seasons (id),
    rank INTEGER NOT NULL,
    warrior_id INTEGER NOT NULL REFERENCES warriors (id),
    rating REAL NOT NULL,
    wins INTEGER NOT NULL,
    losses INTEGER NOT NULL,
    ties INTEGER NOT NULL,
    PRIMARY KEY (season_id, rank)
) STRICT, WITHOUT ROWID;

-- Warriors as anybody may see them.
CREATE VIEW shown AS
SELECT w.id, w.season_id, w.player_id, w.submitted_at, w.active, w.hidden, w.name,
    CASE
        WHEN w.house IS NOT NULL THEN 'Segfight'
        WHEN p.deleted_at IS NOT NULL THEN 'deleted player'
        WHEN p.name_hidden = 1 THEN 'hidden name'
        ELSE p.name
    END AS player,
    w.house IS NOT NULL AS house,
    w.active = 1 AND w.hidden = 0 AND coalesce(p.blocked, 0) = 0 AS on_ladder
FROM warriors w LEFT JOIN players p ON p.id = w.player_id;

-- Standings of seasons whose standings are not final yet.
CREATE VIEW live AS
SELECT s.season_id,
    row_number() OVER (
        PARTITION BY s.season_id
        ORDER BY coalesce(r.rating, 1500) DESC, s.submitted_at, s.id
    ) AS rank,
    s.id AS warrior_id, s.player_id, s.name, s.player, s.house,
    coalesce(r.rating, 1500.0) AS rating, coalesce(r.wins, 0) AS wins,
    coalesce(r.losses, 0) AS losses, coalesce(r.ties, 0) AS ties,
    coalesce(r.to_play, 0) AS to_play
FROM shown s LEFT JOIN ratings r ON r.warrior_id = s.id
WHERE s.active = 1 AND s.on_ladder = 1;

-- The same columns for finished weeks. The numbers never change, but names and warriors can still
-- be hidden.
CREATE VIEW final AS
SELECT f.season_id, f.rank, f.warrior_id, s.player_id, s.name, s.player, s.house,
    f.rating, f.wins, f.losses, f.ties, 0 AS to_play
FROM final_standings f JOIN shown s ON s.id = f.warrior_id
WHERE s.hidden = 0;
-- edited
