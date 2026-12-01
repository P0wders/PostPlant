//! Player profiles over many matches.

use crate::stats::{Line, MatchStats, PlayerStats, Record, Side};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerProfile {
    pub puuid: String,
    /// Name and tag from the most recent match.
    pub name: String,
    pub tag: String,
    pub matches: Record,
    pub total: Line,
    pub attack: Line,
    pub defense: Line,
    /// Matches per map display name.
    pub maps: BTreeMap<String, Record>,
    /// Matches per agent content ID.
    pub agents: BTreeMap<String, Record>,
    /// Sites the player's team planted on while the player was attacking.
    pub plant_sites: BTreeMap<String, u32>,
    /// Attack rounds won and lost per map.
    pub attack_by_map: BTreeMap<String, Record>,
    /// Defense rounds won and lost per map.
    pub defense_by_map: BTreeMap<String, Record>,
}

impl PlayerProfile {
    /// Adds a match. Matches are added oldest first, so the name ends up
    /// being the most recent one.
    fn add(&mut self, m: &MatchStats, p: &PlayerStats) {
        self.puuid = p.puuid.clone();
        self.name = p.name.clone();
        self.tag = p.tag.clone();
        let won = m.team(&p.team).is_some_and(|t| t.won);
        self.matches.add(won);
        self.total.merge(&p.total);
        self.attack.merge(&p.attack);
        self.defense.merge(&p.defense);
        self.maps.entry(m.map.clone()).or_default().add(won);
        self.agents.entry(p.agent.clone()).or_default().add(won);
        for r in &m.rounds {
            let Some(tr) = r.team(&p.team) else { continue };
            let won = r.winner == p.team;
            match tr.side {
                Some(Side::Attack) => {
                    self.attack_by_map.entry(m.map.clone()).or_default().add(won);
                    if let Some(plant) = &r.plant
                        && !plant.site.is_empty()
                    {
                        *self.plant_sites.entry(plant.site.clone()).or_default() += 1;
                    }
                }
                Some(Side::Defense) => self.defense_by_map.entry(m.map.clone()).or_default().add(won),
                None => {}
            }
        }
    }
}

/// Profiles of every player in the matches, most matches first.
pub fn profiles<'a>(matches: impl IntoIterator<Item = &'a MatchStats>) -> Vec<PlayerProfile> {
    let mut matches: Vec<&MatchStats> = matches.into_iter().collect();
    matches.sort_by_key(|m| m.start_ms);
    let mut by_puuid: HashMap<&str, PlayerProfile> = HashMap::new();
    for m in &matches {
        for p in &m.players {
            by_puuid.entry(p.puuid.as_str()).or_default().add(m, p);
        }
    }
    let mut out: Vec<PlayerProfile> = by_puuid.into_values().collect();
    out.sort_by(|a, b| {
        b.matches
            .played
            .cmp(&a.matches.played)
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// The profile of one player, or `None` if they are in none of the matches.
pub fn player_profile<'a>(
    puuid: &str,
    matches: impl IntoIterator<Item = &'a MatchStats>,
) -> Option<PlayerProfile> {
    let mut matches: Vec<&MatchStats> = matches.into_iter().collect();
    matches.sort_by_key(|m| m.start_ms);
    let mut profile: Option<PlayerProfile> = None;
    for m in matches {
        if let Some(p) = m.player(puuid) {
            profile.get_or_insert_with(PlayerProfile::default).add(m, p);
        }
    }
    profile
}
