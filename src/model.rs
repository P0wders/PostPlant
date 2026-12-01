//! The match-details document, as Riot returns it.
//!
//! These types mirror `MatchDto` from the official `VAL-MATCH-V1` endpoint
//! (`/val/match/v1/matches/{matchId}`).
//!
//! Every field is optional on input: missing fields and `null` read as their
//! default (empty string, zero, empty list), so a document from another game
//! mode or an older patch still loads. Unknown fields are ignored.

use serde::{Deserialize, Deserializer, Serialize};

/// Reads `null` as the type's default, for fields Riot sometimes sends as null.
fn nullable<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// A whole match: what `VAL-MATCH-V1` returns for one match ID.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Match {
    #[serde(deserialize_with = "nullable")]
    pub match_info: MatchInfo,
    #[serde(deserialize_with = "nullable")]
    pub players: Vec<Player>,
    #[serde(deserialize_with = "nullable")]
    pub coaches: Vec<Coach>,
    #[serde(deserialize_with = "nullable")]
    pub teams: Vec<TeamResult>,
    #[serde(deserialize_with = "nullable")]
    pub round_results: Vec<RoundResult>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MatchInfo {
    #[serde(deserialize_with = "nullable")]
    pub match_id: String,
    /// Asset path of the map, e.g. `/Game/Maps/Bonsai/Bonsai` (Split).
    /// See [`crate::maps::map_name`].
    #[serde(deserialize_with = "nullable")]
    pub map_id: String,
    #[serde(deserialize_with = "nullable")]
    pub game_length_millis: i64,
    /// Unix time in milliseconds.
    #[serde(deserialize_with = "nullable")]
    pub game_start_millis: i64,
    #[serde(deserialize_with = "nullable")]
    pub provisioning_flow_id: String,
    #[serde(deserialize_with = "nullable")]
    pub is_completed: bool,
    #[serde(deserialize_with = "nullable")]
    pub custom_game_name: String,
    /// `competitive`, `unrated`, `swiftplay`, `spikerush`, `premier`, … (empty
    /// for custom games).
    #[serde(deserialize_with = "nullable")]
    pub queue_id: String,
    #[serde(deserialize_with = "nullable")]
    pub game_mode: String,
    #[serde(deserialize_with = "nullable")]
    pub is_ranked: bool,
    #[serde(deserialize_with = "nullable")]
    pub season_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Player {
    #[serde(deserialize_with = "nullable")]
    pub puuid: String,
    #[serde(deserialize_with = "nullable")]
    pub game_name: String,
    #[serde(deserialize_with = "nullable")]
    pub tag_line: String,
    /// `Red` or `Blue` in standard modes.
    #[serde(deserialize_with = "nullable")]
    pub team_id: String,
    #[serde(deserialize_with = "nullable")]
    pub party_id: String,
    /// The agent's content ID (see [`crate::Content`] for names).
    #[serde(deserialize_with = "nullable")]
    pub character_id: String,
    /// The totals Riot computed. `None` when the document leaves them out.
    pub stats: Option<ReportedStats>,
    #[serde(deserialize_with = "nullable")]
    pub competitive_tier: u32,
    #[serde(deserialize_with = "nullable")]
    pub player_card: String,
    #[serde(deserialize_with = "nullable")]
    pub player_title: String,
    #[serde(deserialize_with = "nullable")]
    pub account_level: u32,
}

/// A player's match totals as Riot reports them. [`crate::Match::check`]
/// compares them with what the library computes from the rounds.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReportedStats {
    #[serde(deserialize_with = "nullable")]
    pub score: i64,
    #[serde(deserialize_with = "nullable")]
    pub rounds_played: u32,
    #[serde(deserialize_with = "nullable")]
    pub kills: u32,
    #[serde(deserialize_with = "nullable")]
    pub deaths: u32,
    #[serde(deserialize_with = "nullable")]
    pub assists: u32,
    #[serde(deserialize_with = "nullable")]
    pub playtime_millis: i64,
    #[serde(deserialize_with = "nullable")]
    pub ability_casts: AbilityCasts,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AbilityCasts {
    #[serde(deserialize_with = "nullable")]
    pub grenade_casts: u32,
    #[serde(deserialize_with = "nullable")]
    pub ability1_casts: u32,
    #[serde(deserialize_with = "nullable")]
    pub ability2_casts: u32,
    #[serde(deserialize_with = "nullable")]
    pub ultimate_casts: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Coach {
    #[serde(deserialize_with = "nullable")]
    pub puuid: String,
    #[serde(deserialize_with = "nullable")]
    pub team_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamResult {
    #[serde(deserialize_with = "nullable")]
    pub team_id: String,
    #[serde(deserialize_with = "nullable")]
    pub won: bool,
    #[serde(deserialize_with = "nullable")]
    pub rounds_played: u32,
    #[serde(deserialize_with = "nullable")]
    pub rounds_won: u32,
    #[serde(deserialize_with = "nullable")]
    pub num_points: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RoundResult {
    /// 0-based.
    #[serde(deserialize_with = "nullable")]
    pub round_num: u32,
    /// `Eliminated`, `Bomb detonated`, `Bomb defused`, `Round timer expired`, …
    /// See [`crate::Outcome::parse`].
    #[serde(deserialize_with = "nullable")]
    pub round_result: String,
    /// `CeremonyAce`, `CeremonyClutch`, `CeremonyFlawless`, `CeremonyThrifty`, …
    #[serde(deserialize_with = "nullable")]
    pub round_ceremony: String,
    #[serde(deserialize_with = "nullable")]
    pub winning_team: String,
    pub bomb_planter: Option<String>,
    pub bomb_defuser: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub plant_round_time: i64,
    #[serde(deserialize_with = "nullable")]
    pub plant_player_locations: Vec<PlayerLocation>,
    pub plant_location: Option<Location>,
    #[serde(deserialize_with = "nullable")]
    pub plant_site: String,
    #[serde(deserialize_with = "nullable")]
    pub defuse_round_time: i64,
    #[serde(deserialize_with = "nullable")]
    pub defuse_player_locations: Vec<PlayerLocation>,
    pub defuse_location: Option<Location>,
    #[serde(deserialize_with = "nullable")]
    pub player_stats: Vec<PlayerRoundStats>,
    /// `Elimination`, `Detonate`, `Defuse`, `Surrendered`, or empty.
    #[serde(deserialize_with = "nullable")]
    pub round_result_code: String,
}

/// A position in world units, as the API reports it (2D: no height).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Location {
    #[serde(deserialize_with = "nullable")]
    pub x: f64,
    #[serde(deserialize_with = "nullable")]
    pub y: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerLocation {
    #[serde(deserialize_with = "nullable")]
    pub puuid: String,
    #[serde(deserialize_with = "nullable")]
    pub view_radians: f64,
    #[serde(deserialize_with = "nullable")]
    pub location: Location,
}

/// One player's round.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerRoundStats {
    #[serde(deserialize_with = "nullable")]
    pub puuid: String,
    /// The kills this player made in the round.
    #[serde(deserialize_with = "nullable")]
    pub kills: Vec<Kill>,
    /// Damage this player dealt, one entry per player hit.
    #[serde(deserialize_with = "nullable")]
    pub damage: Vec<Damage>,
    /// Combat score for the round.
    #[serde(deserialize_with = "nullable")]
    pub score: i64,
    #[serde(deserialize_with = "nullable")]
    pub economy: Economy,
    #[serde(deserialize_with = "nullable")]
    pub ability: Ability,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Kill {
    #[serde(deserialize_with = "nullable")]
    pub time_since_game_start_millis: i64,
    #[serde(deserialize_with = "nullable")]
    pub time_since_round_start_millis: i64,
    /// Empty, or the victim's own PUUID, for deaths no player caused.
    #[serde(deserialize_with = "nullable")]
    pub killer: String,
    #[serde(deserialize_with = "nullable")]
    pub victim: String,
    pub victim_location: Option<Location>,
    #[serde(deserialize_with = "nullable")]
    pub assistants: Vec<String>,
    /// Where every living player stood, and looked, at the moment of the kill.
    #[serde(deserialize_with = "nullable")]
    pub player_locations: Vec<PlayerLocation>,
    #[serde(deserialize_with = "nullable")]
    pub finishing_damage: FinishingDamage,
}

impl Kill {
    /// Where `puuid` stood at the moment of this kill, if the document says.
    pub fn location_of(&self, puuid: &str) -> Option<&PlayerLocation> {
        self.player_locations.iter().find(|l| l.puuid == puuid)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FinishingDamage {
    /// `Weapon`, `Ability`, `Bomb`, `Melee`, `Fall`, …
    #[serde(deserialize_with = "nullable")]
    pub damage_type: String,
    /// A weapon's content ID, or `Ability1`, `Ability2`, `GrenadeAbility`,
    /// `Ultimate` for abilities.
    #[serde(deserialize_with = "nullable")]
    pub damage_item: String,
    #[serde(deserialize_with = "nullable")]
    pub is_secondary_fire_mode: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Damage {
    #[serde(deserialize_with = "nullable")]
    pub receiver: String,
    #[serde(deserialize_with = "nullable")]
    pub damage: i64,
    #[serde(deserialize_with = "nullable")]
    pub legshots: u32,
    #[serde(deserialize_with = "nullable")]
    pub bodyshots: u32,
    #[serde(deserialize_with = "nullable")]
    pub headshots: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Economy {
    /// Value of everything the player held once the buy phase ended.
    #[serde(deserialize_with = "nullable")]
    pub loadout_value: i64,
    #[serde(deserialize_with = "nullable")]
    pub weapon: String,
    #[serde(deserialize_with = "nullable")]
    pub armor: String,
    #[serde(deserialize_with = "nullable")]
    pub remaining: i64,
    #[serde(deserialize_with = "nullable")]
    pub spent: i64,
}

/// Ability effects. Riot usually sends these as `null`; kept as raw JSON.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ability {
    pub grenade_effects: serde_json::Value,
    pub ability1_effects: serde_json::Value,
    pub ability2_effects: serde_json::Value,
    pub ultimate_effects: serde_json::Value,
}
