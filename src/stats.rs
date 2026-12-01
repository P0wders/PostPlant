//! Match statistics computed from the rounds of a match document.
//!
//! [`analyze`] (or [`crate::Match::match_stats`]) walks every round once and
//! produces [`MatchStats`]: the scoreboard with attack and defense splits,
//! every round with each team's economy and buy, every kill with positions,
//! and every clutch.
//!
//! Definitions:
//! * **ACS**: combat score per round, as the game shows it.
//! * **ADR**: damage dealt to enemies per round.
//! * **KAST**: share of rounds with a kill, an assist, survival or a traded death.
//! * **Trade**: killing an enemy within [`TRADE_WINDOW_MS`] of that enemy
//!   killing a teammate. The teammate's death counts as traded.
//! * **First kill / first death**: the round's first kill between players
//!   of opposing teams.
//! * **Clutch**: the moment a team is down to one living player while the
//!   other team still has players alive. Won when that team wins the round.
//!   Both teams can be in a clutch in the same round (a 1v1).
//! * **Buy**: from the team's average loadout value; see [`Buy`].
//! * **Sides**: not in the document. Inferred from the round number, the
//!   mode's half length and which team planted and defused; see
//!   [`MatchStats::half_length`] and [`MatchStats::first_attackers`].

use crate::model::{Kill, Location, Match, Player, RoundResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// How soon after a teammate's death killing their killer counts as a trade.
pub const TRADE_WINDOW_MS: i64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    Attack,
    Defense,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Attack => Side::Defense,
            Side::Defense => Side::Attack,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Side::Attack => "attack",
            Side::Defense => "defense",
        }
    }
}

/// What a team bought for a round.
///
/// Pistol rounds are the first round of each half. Other rounds are
/// classified by the team's average loadout value per player: under 1,000
/// credits eco, under 2,000 semi-eco, under 4,000 semi-buy, otherwise full buy
/// (the usual community thresholds of 5k / 10k / 20k for a team of five).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Buy {
    Pistol,
    Eco,
    SemiEco,
    SemiBuy,
    FullBuy,
}

impl Buy {
    pub const ALL: [Buy; 5] = [Buy::Pistol, Buy::Eco, Buy::SemiEco, Buy::SemiBuy, Buy::FullBuy];

    pub fn label(self) -> &'static str {
        match self {
            Buy::Pistol => "pistol",
            Buy::Eco => "eco",
            Buy::SemiEco => "semi-eco",
            Buy::SemiBuy => "semi-buy",
            Buy::FullBuy => "full buy",
        }
    }

    /// The buy for a non-pistol round, from the average loadout per player.
    pub fn from_average_loadout(average: f64) -> Buy {
        if average < 1_000.0 {
            Buy::Eco
        } else if average < 2_000.0 {
            Buy::SemiEco
        } else if average < 4_000.0 {
            Buy::SemiBuy
        } else {
            Buy::FullBuy
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// How a round ended.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Outcome {
    Elimination,
    SpikeDetonated,
    SpikeDefused,
    TimeExpired,
    Surrendered,
    /// Anything else, with the document's `roundResult` text.
    Other(String),
}

impl Outcome {
    /// From a round's `roundResult` and `roundResultCode`.
    pub fn parse(result: &str, code: &str) -> Outcome {
        let s = format!("{result} {code}").to_ascii_lowercase();
        if s.contains("surrender") {
            Outcome::Surrendered
        } else if s.contains("defus") {
            Outcome::SpikeDefused
        } else if s.contains("detonat") {
            Outcome::SpikeDetonated
        } else if s.contains("elimin") {
            Outcome::Elimination
        } else if s.contains("time") {
            Outcome::TimeExpired
        } else {
            Outcome::Other(result.to_string())
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Outcome::Elimination => "elimination",
            Outcome::SpikeDetonated => "spike detonated",
            Outcome::SpikeDefused => "spike defused",
            Outcome::TimeExpired => "time expired",
            Outcome::Surrendered => "surrendered",
            Outcome::Other(s) => s,
        }
    }
}

/// Rounds (or matches) played and won.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub played: u32,
    pub won: u32,
}

impl Record {
    pub fn add(&mut self, won: bool) {
        self.played += 1;
        self.won += won as u32;
    }

    pub fn lost(&self) -> u32 {
        self.played - self.won
    }

    /// Between 0 and 1; 0 when nothing was played.
    pub fn win_rate(&self) -> f64 {
        ratio(self.won as f64, self.played as f64)
    }
}

fn ratio(a: f64, b: f64) -> f64 {
    if b == 0.0 { 0.0 } else { a / b }
}

/// Counters for a player over some rounds: the whole match, one side, or many
/// matches. The rate methods divide by [`Line::rounds`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub rounds: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    /// Combat score.
    pub score: i64,
    /// Damage dealt to enemies.
    pub damage: i64,
    /// Damage taken from enemies.
    pub damage_received: i64,
    /// Hits on enemies, by body part.
    pub headshots: u32,
    pub bodyshots: u32,
    pub legshots: u32,
    pub kast_rounds: u32,
    pub first_kills: u32,
    pub first_deaths: u32,
    pub trade_kills: u32,
    pub traded_deaths: u32,
    /// Rounds with 2, 3, 4 and 5 or more kills.
    pub multi_kills: [u32; 4],
    pub clutches_won: u32,
    pub clutches_lost: u32,
    pub plants: u32,
    pub defuses: u32,
    pub credits_spent: i64,
    pub loadout_value: i64,
}

impl Line {
    fn per_round(&self, v: f64) -> f64 {
        ratio(v, self.rounds as f64)
    }

    /// Average combat score.
    pub fn acs(&self) -> f64 {
        self.per_round(self.score as f64)
    }

    /// Average damage per round.
    pub fn adr(&self) -> f64 {
        self.per_round(self.damage as f64)
    }

    /// Kills per round.
    pub fn kpr(&self) -> f64 {
        self.per_round(self.kills as f64)
    }

    /// Share of rounds with a kill, assist, survival or traded death (0 to 1).
    pub fn kast(&self) -> f64 {
        self.per_round(self.kast_rounds as f64)
    }

    /// Share of hits that were headshots (0 to 1).
    pub fn headshot_rate(&self) -> f64 {
        ratio(
            self.headshots as f64,
            (self.headshots + self.bodyshots + self.legshots) as f64,
        )
    }

    /// Kills per death; the kill count when there were no deaths.
    pub fn kd(&self) -> f64 {
        self.kills as f64 / self.deaths.max(1) as f64
    }

    pub fn plus_minus(&self) -> i64 {
        self.kills as i64 - self.deaths as i64
    }

    /// First kills minus first deaths.
    pub fn first_kill_diff(&self) -> i64 {
        self.first_kills as i64 - self.first_deaths as i64
    }

    pub fn average_loadout(&self) -> f64 {
        self.per_round(self.loadout_value as f64)
    }

    /// Adds another line's counters to this one.
    pub fn merge(&mut self, o: &Line) {
        self.rounds += o.rounds;
        self.kills += o.kills;
        self.deaths += o.deaths;
        self.assists += o.assists;
        self.score += o.score;
        self.damage += o.damage;
        self.damage_received += o.damage_received;
        self.headshots += o.headshots;
        self.bodyshots += o.bodyshots;
        self.legshots += o.legshots;
        self.kast_rounds += o.kast_rounds;
        self.first_kills += o.first_kills;
        self.first_deaths += o.first_deaths;
        self.trade_kills += o.trade_kills;
        self.traded_deaths += o.traded_deaths;
        for (a, b) in self.multi_kills.iter_mut().zip(o.multi_kills) {
            *a += b;
        }
        self.clutches_won += o.clutches_won;
        self.clutches_lost += o.clutches_lost;
        self.plants += o.plants;
        self.defuses += o.defuses;
        self.credits_spent += o.credits_spent;
        self.loadout_value += o.loadout_value;
    }
}

/// A player's match.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerStats {
    pub puuid: String,
    pub name: String,
    pub tag: String,
    pub team: String,
    /// The agent's content ID (see [`crate::Content`] for its name).
    pub agent: String,
    pub competitive_tier: u32,
    pub party: String,
    pub account_level: u32,
    pub ability_casts: crate::model::AbilityCasts,
    pub total: Line,
    pub attack: Line,
    pub defense: Line,
}

impl PlayerStats {
    fn new(p: &Player) -> PlayerStats {
        PlayerStats {
            puuid: p.puuid.clone(),
            name: p.game_name.clone(),
            tag: p.tag_line.clone(),
            team: p.team_id.clone(),
            agent: p.character_id.clone(),
            competitive_tier: p.competitive_tier,
            party: p.party_id.clone(),
            account_level: p.account_level,
            ability_casts: p.stats.as_ref().map(|s| s.ability_casts).unwrap_or_default(),
            ..PlayerStats::default()
        }
    }

    /// `Name#TAG`, or just the name when the tag is unknown.
    pub fn riot_id(&self) -> String {
        if self.tag.is_empty() {
            self.name.clone()
        } else {
            format!("{}#{}", self.name, self.tag)
        }
    }

    pub fn side(&self, side: Side) -> &Line {
        match side {
            Side::Attack => &self.attack,
            Side::Defense => &self.defense,
        }
    }
}

/// A team's match.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamStats {
    /// `Red` or `Blue` in standard modes.
    pub id: String,
    pub won: bool,
    pub rounds_won: u32,
    pub rounds_played: u32,
    pub attack: Record,
    pub defense: Record,
    pub pistol: Record,
    /// Rounds by buy, indexed like [`Buy::ALL`]; see [`TeamStats::buy`].
    pub buys: [Record; 5],
}

impl TeamStats {
    pub fn side(&self, side: Side) -> Record {
        match side {
            Side::Attack => self.attack,
            Side::Defense => self.defense,
        }
    }

    pub fn buy(&self, buy: Buy) -> Record {
        self.buys[buy.index()]
    }
}

/// A position at the moment of a kill, plant or defuse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub x: f64,
    pub y: f64,
    /// Where the player looked, in radians, when the document says.
    pub view_radians: Option<f64>,
}

impl Position {
    fn from_location(l: Location) -> Position {
        Position {
            x: l.x,
            y: l.y,
            view_radians: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plant {
    pub site: String,
    pub planter: Option<String>,
    pub round_time_ms: i64,
    pub position: Option<Position>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Defuse {
    pub defuser: Option<String>,
    pub round_time_ms: i64,
    pub position: Option<Position>,
}

/// One team's round.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TeamRound {
    pub team: String,
    pub side: Option<Side>,
    pub buy: Buy,
    pub loadout_value: i64,
    pub spent: i64,
    pub remaining: i64,
    pub kills: u32,
}

/// One player's round.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerRound {
    pub puuid: String,
    pub team: String,
    pub kills: u32,
    pub assists: u32,
    pub died: bool,
    pub traded: bool,
    pub kast: bool,
    pub damage: i64,
    pub score: i64,
    pub loadout_value: i64,
    pub spent: i64,
    pub remaining: i64,
    /// Content IDs of the weapon and armor held after the buy phase.
    pub weapon: String,
    pub armor: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundStats {
    /// 1-based.
    pub number: u32,
    pub winner: String,
    pub outcome: Outcome,
    /// The document's ceremony (`CeremonyAce`, `CeremonyClutch`, …).
    pub ceremony: String,
    pub attackers: Option<String>,
    pub plant: Option<Plant>,
    pub defuse: Option<Defuse>,
    pub teams: Vec<TeamRound>,
    pub players: Vec<PlayerRound>,
}

impl RoundStats {
    pub fn team(&self, id: &str) -> Option<&TeamRound> {
        self.teams.iter().find(|t| t.team == id)
    }

    pub fn side(&self, side: Side) -> Option<&TeamRound> {
        self.teams.iter().find(|t| t.side == Some(side))
    }
}

/// A kill (or a death no player caused: `killer` is `None`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KillEvent {
    /// 1-based round number.
    pub round: u32,
    pub round_time_ms: i64,
    pub game_time_ms: i64,
    pub killer: Option<String>,
    pub victim: String,
    pub assistants: Vec<String>,
    pub killer_team: Option<String>,
    pub victim_team: String,
    pub killer_side: Option<Side>,
    /// `Weapon`, `Ability`, `Bomb`, `Melee`, `Fall`, …
    pub damage_type: String,
    /// Weapon content ID, or the ability slot.
    pub damage_item: String,
    pub secondary_fire: bool,
    pub killer_position: Option<Position>,
    pub victim_position: Option<Position>,
    /// The round's first kill.
    pub first: bool,
    /// Avenged a teammate killed by the victim within [`TRADE_WINDOW_MS`].
    pub trade: bool,
    /// Killed a teammate.
    pub team_kill: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clutch {
    /// 1-based round number.
    pub round: u32,
    pub player: String,
    pub team: String,
    /// Opponents alive when the clutch began (the X of 1vX).
    pub opponents: u32,
    pub won: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MatchStats {
    pub match_id: String,
    /// The map's display name (see [`crate::maps::map_name`]).
    pub map: String,
    pub map_path: String,
    pub queue: String,
    pub game_mode: String,
    pub ranked: bool,
    pub completed: bool,
    pub start_ms: i64,
    pub length_ms: i64,
    /// Rounds per half used to tell sides apart (12 in competitive).
    pub half_length: u32,
    /// The team that attacked in round 1, when sides could be told apart.
    pub first_attackers: Option<String>,
    pub teams: Vec<TeamStats>,
    pub players: Vec<PlayerStats>,
    pub rounds: Vec<RoundStats>,
    pub kills: Vec<KillEvent>,
    pub clutches: Vec<Clutch>,
}

impl MatchStats {
    pub fn player(&self, puuid: &str) -> Option<&PlayerStats> {
        self.players.iter().find(|p| p.puuid == puuid)
    }

    pub fn team(&self, id: &str) -> Option<&TeamStats> {
        self.teams.iter().find(|t| t.id == id)
    }

    pub fn winner(&self) -> Option<&TeamStats> {
        self.teams.iter().find(|t| t.won)
    }

    /// The players of a team.
    pub fn roster<'a>(&'a self, team: &'a str) -> impl Iterator<Item = &'a PlayerStats> + 'a {
        self.players.iter().filter(move |p| p.team == team)
    }
}

/// Which team attacks in each round.
struct Schedule {
    half: u32,
    /// (first attackers, first defenders)
    order: Option<(String, String)>,
}

impl Schedule {
    /// Whether the team that attacked first attacks in `round` (0-based).
    /// Sides swap at each half, then every overtime round.
    fn first_attack(half: u32, round: u32) -> bool {
        if half == 0 || round < half {
            true
        } else if round < 2 * half {
            false
        } else {
            (round - 2 * half).is_multiple_of(2)
        }
    }

    fn attackers(&self, round: u32) -> Option<&str> {
        let (a, b) = self.order.as_ref()?;
        Some(if Self::first_attack(self.half, round) {
            a
        } else {
            b
        })
    }

    fn side(&self, team: &str, round: u32) -> Option<Side> {
        let attackers = self.attackers(round)?;
        let (a, b) = self.order.as_ref()?;
        if team == attackers {
            Some(Side::Attack)
        } else if team == a || team == b {
            Some(Side::Defense)
        } else {
            None
        }
    }

    /// Picks the half length and starting attackers that agree best with who
    /// planted and who defused. Ties go to the mode's usual half length and
    /// to Red attacking first.
    fn infer(m: &Match, teams: &[String], team_of: &HashMap<&str, &str>) -> Schedule {
        let default_half = default_half_length(&m.match_info.queue_id);
        if teams.len() != 2 {
            return Schedule {
                half: default_half,
                order: None,
            };
        }
        let mut halves = vec![default_half];
        for h in [12, 4, 3] {
            if !halves.contains(&h) {
                halves.push(h);
            }
        }
        let orders = [
            (teams[0].clone(), teams[1].clone()),
            (teams[1].clone(), teams[0].clone()),
        ];
        let mut best: Option<(i64, Schedule)> = None;
        for &half in &halves {
            for (a, b) in &orders {
                let mut score = 0i64;
                for r in &m.round_results {
                    let attackers = if Self::first_attack(half, r.round_num) {
                        a
                    } else {
                        b
                    };
                    let defenders = if attackers == a { b } else { a };
                    if let Some(team) = planter(r).and_then(|p| team_of.get(p)) {
                        score += if *team == attackers { 1 } else { -1 };
                    }
                    if let Some(team) = defuser(r).and_then(|p| team_of.get(p)) {
                        score += if *team == defenders { 1 } else { -1 };
                    }
                }
                if best.as_ref().is_none_or(|(s, _)| score > *s) {
                    best = Some((
                        score,
                        Schedule {
                            half,
                            order: Some((a.clone(), b.clone())),
                        },
                    ));
                }
            }
        }
        best.map(|(_, s)| s).unwrap_or(Schedule {
            half: default_half,
            order: None,
        })
    }
}

/// Rounds per half for a queue: 4 in Swiftplay, 3 in Spike Rush, otherwise 12.
pub fn default_half_length(queue: &str) -> u32 {
    match queue.to_ascii_lowercase().as_str() {
        "swiftplay" => 4,
        "spikerush" => 3,
        _ => 12,
    }
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|s| !s.is_empty())
}

fn planter(r: &RoundResult) -> Option<&str> {
    non_empty(&r.bomb_planter)
}

fn defuser(r: &RoundResult) -> Option<&str> {
    non_empty(&r.bomb_defuser)
}

/// The playing teams, Red first and Blue second when present.
fn team_ids(m: &Match) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let from_teams = m.teams.iter().map(|t| &t.team_id);
    let from_players = m.players.iter().map(|p| &p.team_id);
    for id in from_teams.chain(from_players) {
        if !id.is_empty() && !id.eq_ignore_ascii_case("neutral") && !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    let rank = |id: &String| match id.as_str() {
        "Red" => 0,
        "Blue" => 1,
        _ => 2,
    };
    ids.sort_by_key(rank);
    ids
}

/// A player's round while it is being worked out.
#[derive(Default)]
struct Working {
    kills: u32,
    assists: u32,
    died: bool,
    traded: bool,
    trade_kills: u32,
    first_kill: bool,
    first_death: bool,
    damage: i64,
    damage_received: i64,
    headshots: u32,
    bodyshots: u32,
    legshots: u32,
    clutch: Option<bool>,
}

/// Computes the statistics of a match.
pub fn analyze(m: &Match) -> MatchStats {
    let teams = team_ids(m);
    let roster: Vec<&Player> = m.players.iter().filter(|p| teams.contains(&p.team_id)).collect();
    let idx: HashMap<&str, usize> = roster
        .iter()
        .enumerate()
        .map(|(i, p)| (p.puuid.as_str(), i))
        .collect();
    let team_of_puuid: HashMap<&str, &str> = roster
        .iter()
        .map(|p| (p.puuid.as_str(), p.team_id.as_str()))
        .collect();
    let team_of: Vec<&str> = roster.iter().map(|p| p.team_id.as_str()).collect();
    let schedule = Schedule::infer(m, &teams, &team_of_puuid);

    let mut players: Vec<PlayerStats> = roster.iter().map(|p| PlayerStats::new(p)).collect();
    let mut team_stats: Vec<TeamStats> = teams
        .iter()
        .map(|id| TeamStats {
            id: id.clone(),
            ..TeamStats::default()
        })
        .collect();
    let mut out = MatchStats {
        match_id: m.match_info.match_id.clone(),
        map: crate::maps::map_name(&m.match_info.map_id).to_string(),
        map_path: m.match_info.map_id.clone(),
        queue: m.match_info.queue_id.clone(),
        game_mode: m.match_info.game_mode.clone(),
        ranked: m.match_info.is_ranked,
        completed: m.match_info.is_completed,
        start_ms: m.match_info.game_start_millis,
        length_ms: m.match_info.game_length_millis,
        half_length: schedule.half,
        first_attackers: schedule.attackers(0).map(str::to_string),
        ..MatchStats::default()
    };

    let mut rounds: Vec<&RoundResult> = m.round_results.iter().collect();
    rounds.sort_by_key(|r| r.round_num);

    for rr in rounds {
        let n = rr.round_num;
        let number = n + 1;
        let mut present = vec![false; roster.len()];
        for ps in &rr.player_stats {
            if let Some(&i) = idx.get(ps.puuid.as_str()) {
                present[i] = true;
            }
        }
        let mut alive = present.clone();
        let mut w: Vec<Working> = (0..roster.len()).map(|_| Working::default()).collect();

        // Kills, in the order they happened.
        let mut kills: Vec<&Kill> = rr.player_stats.iter().flat_map(|ps| &ps.kills).collect();
        kills.sort_by_key(|k| k.time_since_round_start_millis);
        let mut history: Vec<(Option<usize>, usize, i64)> = Vec::new();
        let mut first_done = false;
        let mut clutch_started = vec![false; teams.len()];
        let mut round_clutches: Vec<(usize, u32)> = Vec::new();
        for k in kills {
            let Some(&v) = idx.get(k.victim.as_str()) else {
                continue;
            };
            let t = k.time_since_round_start_millis;
            let killer = idx.get(k.killer.as_str()).copied().filter(|&i| i != v);
            let team_kill = killer.is_some_and(|i| team_of[i] == team_of[v]);
            let mut first = false;
            let mut trade = false;
            if let Some(ki) = killer
                && !team_kill
            {
                w[ki].kills += 1;
                if !first_done {
                    first_done = true;
                    first = true;
                    w[ki].first_kill = true;
                    w[v].first_death = true;
                }
                for &(prev_killer, prev_victim, prev_t) in history.iter().rev() {
                    if t - prev_t > TRADE_WINDOW_MS {
                        break;
                    }
                    if prev_killer == Some(v) && team_of[prev_victim] == team_of[ki] {
                        trade = true;
                        w[prev_victim].traded = true;
                    }
                }
                w[ki].trade_kills += trade as u32;
            }
            w[v].died = true;
            alive[v] = false;
            for a in &k.assistants {
                if let Some(&ai) = idx.get(a.as_str())
                    && Some(ai) != killer
                    && ai != v
                {
                    w[ai].assists += 1;
                }
            }
            history.push((killer, v, t));

            for (ti, team) in teams.iter().enumerate() {
                if clutch_started[ti] {
                    continue;
                }
                let mut own = (0..roster.len()).filter(|&i| alive[i] && team_of[i] == team);
                let (Some(last), None) = (own.next(), own.next()) else {
                    continue;
                };
                let opponents = (0..roster.len())
                    .filter(|&i| alive[i] && team_of[i] != team)
                    .count() as u32;
                if opponents > 0 {
                    clutch_started[ti] = true;
                    round_clutches.push((last, opponents));
                }
            }

            let position = |puuid: &str| {
                k.location_of(puuid).map(|l| Position {
                    x: l.location.x,
                    y: l.location.y,
                    view_radians: Some(l.view_radians),
                })
            };
            out.kills.push(KillEvent {
                round: number,
                round_time_ms: t,
                game_time_ms: k.time_since_game_start_millis,
                killer: killer.map(|i| roster[i].puuid.clone()),
                victim: k.victim.clone(),
                assistants: k.assistants.clone(),
                killer_team: killer.map(|i| team_of[i].to_string()),
                victim_team: team_of[v].to_string(),
                killer_side: killer.and_then(|i| schedule.side(team_of[i], n)),
                damage_type: k.finishing_damage.damage_type.clone(),
                damage_item: k.finishing_damage.damage_item.clone(),
                secondary_fire: k.finishing_damage.is_secondary_fire_mode,
                killer_position: killer.and_then(|i| position(&roster[i].puuid)),
                victim_position: k
                    .victim_location
                    .map(Position::from_location)
                    .or_else(|| position(&k.victim)),
                first,
                trade,
                team_kill,
            });
        }

        for &(player, opponents) in &round_clutches {
            let won = rr.winning_team == team_of[player];
            w[player].clutch = Some(won);
            out.clutches.push(Clutch {
                round: number,
                player: roster[player].puuid.clone(),
                team: team_of[player].to_string(),
                opponents,
                won,
            });
        }

        // Damage, economy and score.
        let mut round_players = Vec::new();
        for ps in &rr.player_stats {
            let Some(&i) = idx.get(ps.puuid.as_str()) else {
                continue;
            };
            for d in &ps.damage {
                let receiver = idx.get(d.receiver.as_str()).copied();
                if receiver.is_some_and(|j| team_of[j] == team_of[i] || j == i) {
                    continue;
                }
                w[i].damage += d.damage;
                w[i].headshots += d.headshots;
                w[i].bodyshots += d.bodyshots;
                w[i].legshots += d.legshots;
                if let Some(j) = receiver {
                    w[j].damage_received += d.damage;
                }
            }
        }
        let planter_i = planter(rr).and_then(|p| idx.get(p)).copied();
        let defuser_i = defuser(rr).and_then(|p| idx.get(p)).copied();
        for ps in &rr.player_stats {
            let Some(&i) = idx.get(ps.puuid.as_str()) else {
                continue;
            };
            let wi = &w[i];
            let survived = !wi.died;
            let kast = wi.kills > 0 || wi.assists > 0 || survived || wi.traded;
            let mut line = Line {
                rounds: 1,
                kills: wi.kills,
                deaths: wi.died as u32,
                assists: wi.assists,
                score: ps.score,
                damage: wi.damage,
                damage_received: wi.damage_received,
                headshots: wi.headshots,
                bodyshots: wi.bodyshots,
                legshots: wi.legshots,
                kast_rounds: kast as u32,
                first_kills: wi.first_kill as u32,
                first_deaths: wi.first_death as u32,
                trade_kills: wi.trade_kills,
                traded_deaths: wi.traded as u32,
                clutches_won: (wi.clutch == Some(true)) as u32,
                clutches_lost: (wi.clutch == Some(false)) as u32,
                plants: (planter_i == Some(i)) as u32,
                defuses: (defuser_i == Some(i)) as u32,
                credits_spent: ps.economy.spent,
                loadout_value: ps.economy.loadout_value,
                ..Line::default()
            };
            if wi.kills >= 2 {
                line.multi_kills[(wi.kills.min(5) - 2) as usize] += 1;
            }
            let p = &mut players[i];
            p.total.merge(&line);
            match schedule.side(team_of[i], n) {
                Some(Side::Attack) => p.attack.merge(&line),
                Some(Side::Defense) => p.defense.merge(&line),
                None => {}
            }
            round_players.push(PlayerRound {
                puuid: ps.puuid.clone(),
                team: team_of[i].to_string(),
                kills: wi.kills,
                assists: wi.assists,
                died: wi.died,
                traded: wi.traded,
                kast,
                damage: wi.damage,
                score: ps.score,
                loadout_value: ps.economy.loadout_value,
                spent: ps.economy.spent,
                remaining: ps.economy.remaining,
                weapon: ps.economy.weapon.clone(),
                armor: ps.economy.armor.clone(),
            });
        }

        // Teams.
        let pistol = n == 0 || (schedule.half > 0 && n == schedule.half);
        let mut team_rounds = Vec::new();
        for (ti, team) in teams.iter().enumerate() {
            let members: Vec<&PlayerRound> = round_players.iter().filter(|p| &p.team == team).collect();
            let loadout: i64 = members.iter().map(|p| p.loadout_value).sum();
            let buy = if pistol {
                Buy::Pistol
            } else {
                Buy::from_average_loadout(ratio(loadout as f64, members.len() as f64))
            };
            let side = schedule.side(team, n);
            let won = &rr.winning_team == team;
            let ts = &mut team_stats[ti];
            ts.rounds_played += 1;
            ts.rounds_won += won as u32;
            match side {
                Some(Side::Attack) => ts.attack.add(won),
                Some(Side::Defense) => ts.defense.add(won),
                None => {}
            }
            if pistol {
                ts.pistol.add(won);
            }
            ts.buys[buy.index()].add(won);
            team_rounds.push(TeamRound {
                team: team.clone(),
                side,
                buy,
                loadout_value: loadout,
                spent: members.iter().map(|p| p.spent).sum(),
                remaining: members.iter().map(|p| p.remaining).sum(),
                kills: members.iter().map(|p| p.kills).sum(),
            });
        }

        let plant = (planter(rr).is_some() || !rr.plant_site.is_empty()).then(|| Plant {
            site: rr.plant_site.clone(),
            planter: planter(rr).map(str::to_string),
            round_time_ms: rr.plant_round_time,
            position: rr.plant_location.map(Position::from_location),
        });
        let defuse = defuser(rr).map(|d| Defuse {
            defuser: Some(d.to_string()),
            round_time_ms: rr.defuse_round_time,
            position: rr.defuse_location.map(Position::from_location),
        });
        out.rounds.push(RoundStats {
            number,
            winner: rr.winning_team.clone(),
            outcome: Outcome::parse(&rr.round_result, &rr.round_result_code),
            ceremony: rr.round_ceremony.clone(),
            attackers: schedule.attackers(n).map(str::to_string),
            plant,
            defuse,
            teams: team_rounds,
            players: round_players,
        });
    }

    // The document's verdict on who won, when it has one.
    for ts in &mut team_stats {
        ts.won = match m.teams.iter().find(|t| t.team_id == ts.id) {
            Some(t) => t.won,
            None => false,
        };
    }
    if !m.teams.iter().any(|t| t.won)
        && let Some(max) = team_stats.iter().map(|t| t.rounds_won).max()
        && team_stats.iter().filter(|t| t.rounds_won == max).count() == 1
    {
        for ts in &mut team_stats {
            ts.won = ts.rounds_won == max;
        }
    }

    out.teams = team_stats;
    out.players = players;
    out
}

/// A total Riot reports that differs from what the library computed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mismatch {
    /// A player's PUUID or a team ID.
    pub who: String,
    pub field: &'static str,
    pub reported: i64,
    pub computed: i64,
}

/// Compares the totals in the document with the computed statistics.
pub fn check(m: &Match) -> Vec<Mismatch> {
    let s = analyze(m);
    let mut out = Vec::new();
    let mut cmp = |who: &str, field: &'static str, reported: i64, computed: i64| {
        if reported != computed {
            out.push(Mismatch {
                who: who.to_string(),
                field,
                reported,
                computed,
            });
        }
    };
    for p in &m.players {
        let (Some(rep), Some(ps)) = (&p.stats, s.player(&p.puuid)) else {
            continue;
        };
        let t = &ps.total;
        cmp(&p.puuid, "kills", rep.kills as i64, t.kills as i64);
        cmp(&p.puuid, "deaths", rep.deaths as i64, t.deaths as i64);
        cmp(&p.puuid, "assists", rep.assists as i64, t.assists as i64);
        cmp(&p.puuid, "score", rep.score, t.score);
        cmp(
            &p.puuid,
            "rounds_played",
            rep.rounds_played as i64,
            t.rounds as i64,
        );
    }
    for t in &m.teams {
        if let Some(ts) = s.team(&t.team_id) {
            cmp(
                &t.team_id,
                "rounds_won",
                t.rounds_won as i64,
                ts.rounds_won as i64,
            );
        }
    }
    out
}
