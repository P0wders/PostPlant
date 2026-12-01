//! # PostPlant
//!
//! Match statistics for VALORANT, computed from Riot's match-details JSON.
//!
//! ```no_run
//! use postplant::Match;
//!
//! let stats = Match::open("match.json")?.match_stats();
//! println!("{} ({})", stats.map, stats.queue);
//! for p in &stats.players {
//!     let t = &p.total;
//!     println!(
//!         "{:16} {}-{}-{}  ACS {:.0}  ADR {:.0}  KAST {:.0}%",
//!         p.name, t.kills, t.deaths, t.assists, t.acs(), t.adr(), t.kast() * 100.0
//!     );
//! }
//! # Ok::<(), postplant::Error>(())
//! ```
//!
//! VALORANT has no demo files: the only record of a match is the document
//! Riot's servers return for it (`VAL-MATCH-V1`). It has every round's kills (with every player's
//! position at that moment), damage, economy, plant and defuse, but no
//! positions over time. PostPlant fetches that document from Riot's API with
//! an API key (`api`), or reads one saved earlier from a file or a string.
//!
//! Modules:
//! * [`model`]: the document's types ([`Match`] and its parts).
//! * [`stats`]: the scoreboard with attack and defense splits, rounds with
//!   each team's economy and buy, kills with positions, and clutches.
//! * [`scouting`]: player profiles over many matches.
//! * [`maps`]: map names and minimap coordinates.
//! * [`content`]: names for the agent, map and weapon IDs.
//! * `api` (feature `riot-api`, on by default): fetch accounts, match lists
//!   and matches from Riot's official API with an API key.

#[cfg(feature = "riot-api")]
pub mod api;
pub mod content;
pub mod error;
pub mod maps;
pub mod model;
pub mod scouting;
pub mod stats;

pub use content::Content;
pub use error::{Error, Result};
pub use model::Match;
pub use stats::{Buy, Line, MatchStats, Outcome, PlayerStats, Record, Side, TeamStats};

use std::path::Path;

impl Match {
    /// Reads a match-details document from a JSON file.
    pub fn open(path: impl AsRef<Path>) -> Result<Match> {
        Match::from_slice(&std::fs::read(path)?)
    }

    pub fn from_slice(json: &[u8]) -> Result<Match> {
        Ok(serde_json::from_slice(json)?)
    }

    pub fn from_json(json: &str) -> Result<Match> {
        Ok(serde_json::from_str(json)?)
    }

    /// Computes every statistic of the match; see [`stats`].
    pub fn match_stats(&self) -> MatchStats {
        stats::analyze(self)
    }

    /// Totals in the document that differ from what the library computed
    /// from the rounds (kills, deaths, assists, score, rounds played, rounds
    /// won). Empty when everything agrees.
    pub fn check(&self) -> Vec<stats::Mismatch> {
        stats::check(self)
    }

    /// The map's display name.
    pub fn map_name(&self) -> &str {
        maps::map_name(&self.match_info.map_id)
    }

    pub fn player(&self, puuid: &str) -> Option<&model::Player> {
        self.players.iter().find(|p| p.puuid == puuid)
    }
}

/// Reads and analyzes every `.json` file in a directory, sorted by file name.
/// A file that cannot be read is returned with its error.
pub fn match_stats_dir(dir: impl AsRef<Path>) -> Result<Vec<(std::path::PathBuf, Result<MatchStats>)>> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")))
        .collect();
    paths.sort();
    Ok(paths
        .into_iter()
        .map(|p| {
            let stats = Match::open(&p).map(|m| m.match_stats());
            (p, stats)
        })
        .collect())
}
