//! Writes the sample data behind the website's demo (the site's `demo/` folder).
//!
//!     cargo run --example demo_data -- ../P0wders.github.io/demo/data.js [matches-folder]
//!
//! Plays out made-up 5v5 matches round by round (duels, trades, plants,
//! defuses, economy, overtime) with made-up players, writes each as a
//! VAL-MATCH-V1 match-details document (optionally into `matches-folder`),
//! then runs PostPlant on them and exports what the demo shows. No real
//! player or match is involved; the output is the same for every run.
//!
//! The data is written as a script (`window.POSTPLANT_DEMO = {...};`) so the
//! demo's page can load it with a `<script>` tag and work when opened straight
//! from disk, with no server. An output path ending in `.json` gets plain JSON.

use postplant::{Match, MatchStats, scouting};
use serde_json::{Value, json};
use std::collections::HashMap;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
    fn chance(&mut self, p: f64) -> bool {
        self.f() < p
    }
    fn index(&mut self, len: usize) -> usize {
        (self.next() % len as u64) as usize
    }
}

const AGENTS: &[(&str, &str)] = &[
    ("agent-jett", "Jett"),
    ("agent-reyna", "Reyna"),
    ("agent-raze", "Raze"),
    ("agent-phoenix", "Phoenix"),
    ("agent-neon", "Neon"),
    ("agent-sova", "Sova"),
    ("agent-fade", "Fade"),
    ("agent-skye", "Skye"),
    ("agent-kayo", "KAY/O"),
    ("agent-omen", "Omen"),
    ("agent-brimstone", "Brimstone"),
    ("agent-astra", "Astra"),
    ("agent-viper", "Viper"),
    ("agent-clove", "Clove"),
    ("agent-killjoy", "Killjoy"),
    ("agent-cypher", "Cypher"),
    ("agent-sage", "Sage"),
    ("agent-deadlock", "Deadlock"),
];

/// Agents the demo player picks.
const YOUR_AGENTS: &[usize] = &[0, 5, 9, 0, 6, 0];

const MAPS: &[&str] = &[
    "/Game/Maps/Ascent/Ascent",
    "/Game/Maps/Duality/Duality",
    "/Game/Maps/Jam/Jam",
    "/Game/Maps/Bonsai/Bonsai",
    "/Game/Maps/Juliett/Juliett",
    "/Game/Maps/Ascent/Ascent",
];

const NAMES: &[&str] = &[
    "Kestrel",
    "Marrow",
    "Tidewater",
    "Quillon",
    "Ashgrove",
    "Vellum",
    "Corvid",
    "Lumen",
    "Brackish",
    "Tamarind",
    "Halyard",
    "Peregrine",
    "Saltpan",
    "Wicklow",
    "Ostrava",
    "Fennel",
    "Glasswing",
    "Ironbark",
    "Nightjar",
    "Pumice",
    "Rookery",
    "Sorrel",
    "Thistle",
    "Umber",
];

/// Weapons by price: what a player holds for a loadout value.
fn weapon_for(loadout: i64) -> &'static str {
    match loadout {
        ..=900 => "weapon-classic",
        901..=1700 => "weapon-sheriff",
        1701..=2600 => "weapon-spectre",
        2601..=3400 => "weapon-bulldog",
        _ => "weapon-vandal",
    }
}

// The schematic map: sites, mid and spawns in world units.
const SITE_A: (f64, f64) = (3000.0, 2200.0);
const SITE_B: (f64, f64) = (-3000.0, 1800.0);
const MID: (f64, f64) = (0.0, 500.0);

struct Player {
    puuid: String,
    name: String,
    tag: String,
    team: &'static str,
    agent: usize,
    skill: f64,
    credits: i64,
    kept: i64,
    // Match totals, reported back in the document.
    kills: u32,
    deaths: u32,
    assists: u32,
    score: i64,
}

#[derive(Default, Clone)]
struct Hits {
    damage: i64,
    head: u32,
    body: u32,
    leg: u32,
}

fn near(rng: &mut Rng, (x, y): (f64, f64), spread: i64) -> (f64, f64) {
    (
        x + rng.range(-spread, spread) as f64,
        y + rng.range(-spread, spread) as f64,
    )
}

fn loc((x, y): (f64, f64)) -> Value {
    json!({ "x": x.round(), "y": y.round() })
}

/// Plays one round and returns its `roundResult` document and the winner.
#[allow(clippy::too_many_arguments)]
fn play_round(
    rng: &mut Rng,
    n: u32,
    players: &mut [Player],
    attackers: &'static str,
    pistol: bool,
    overtime: bool,
    loss_streak: &HashMap<&'static str, u32>,
    game_ms: &mut i64,
) -> (Value, &'static str) {
    let defenders = if attackers == "Red" { "Blue" } else { "Red" };
    let np = players.len();

    // Economy: each team decides how much to buy.
    let mut loadout = vec![0i64; np];
    let mut spent = vec![0i64; np];
    for team in ["Red", "Blue"] {
        let members: Vec<usize> = (0..np).filter(|&i| players[i].team == team).collect();
        if overtime {
            for &i in &members {
                players[i].credits = 5000;
            }
        }
        let avg = members
            .iter()
            .map(|&i| players[i].credits + players[i].kept)
            .sum::<i64>()
            / 5;
        let streak = loss_streak.get(team).copied().unwrap_or(0);
        for &i in &members {
            let p = &mut players[i];
            let budget = p.credits + p.kept;
            let target = if pistol {
                rng.range(650, 800)
            } else if avg >= 3900 {
                rng.range(3900, 4700)
            } else if avg >= 2600 || (streak >= 2 && avg >= 2000) {
                rng.range(1900, 3100)
            } else {
                rng.range(300, 900)
            };
            let value = target.min(budget).max(p.kept.min(budget));
            loadout[i] = value;
            spent[i] = (value - p.kept).max(0).min(p.credits);
            p.credits -= spent[i];
        }
    }

    let mut alive = vec![true; np];
    let mut hits: HashMap<(usize, usize), Hits> = HashMap::new();
    let mut kills: Vec<Vec<Value>> = vec![Vec::new(); np];
    let mut round_kills = vec![0u32; np];
    let mut round_assists = vec![0u32; np];
    let mut t = rng.range(9_000, 22_000);
    let mut plant: Option<(usize, i64, &'static str, (f64, f64))> = None;
    let mut last_killer: Option<usize> = None;
    let mut ended_by: &str = "";
    let focus_site = if rng.chance(0.5) {
        ("A", SITE_A)
    } else {
        ("B", SITE_B)
    };

    let team_alive = |alive: &[bool], team: &str, players: &[Player]| -> Vec<usize> {
        (0..players.len())
            .filter(|&i| alive[i] && players[i].team == team)
            .collect()
    };

    loop {
        let atk = team_alive(&alive, attackers, players);
        let def = team_alive(&alive, defenders, players);
        if atk.is_empty() || def.is_empty() {
            break;
        }
        if let Some((_, at, _, _)) = plant
            && t >= at + 45_000
        {
            ended_by = "detonate";
            break;
        }
        if plant.is_none() && t >= 100_000 {
            ended_by = "time";
            break;
        }
        if plant.is_none() && t > 28_000 && rng.chance(0.3) && atk.len() >= def.len().saturating_sub(1) {
            let planter = atk[rng.index(atk.len())];
            plant = Some((planter, t, focus_site.0, near(rng, focus_site.1, 250)));
            t += rng.range(2_000, 8_000);
            continue;
        }

        // A duel. Half the time the last killer is in it again: that makes trades.
        let a = match last_killer {
            Some(k) if alive[k] && players[k].team == attackers && rng.chance(0.5) => k,
            _ => atk[rng.index(atk.len())],
        };
        let d = match last_killer {
            Some(k) if alive[k] && players[k].team == defenders && rng.chance(0.5) => k,
            _ => def[rng.index(def.len())],
        };
        let power = |i: usize| players[i].skill * (0.55 + loadout[i] as f64 / 4700.0);
        let mut pa = power(a) * if plant.is_some() { 1.15 } else { 0.95 };
        let pd = power(d);
        pa *= (atk.len() as f64 / def.len() as f64).sqrt();
        let (killer, victim) = if rng.f() < pa / (pa + pd) { (a, d) } else { (d, a) };

        // Damage: an assistant may have softened the victim up.
        let killer_team = players[killer].team;
        let mates: Vec<usize> = team_alive(&alive, killer_team, players)
            .into_iter()
            .filter(|&i| i != killer)
            .collect();
        let mut assistants = Vec::new();
        let mut killer_damage = 150;
        if !mates.is_empty() && rng.chance(0.35) {
            let helper = mates[rng.index(mates.len())];
            let dmg = rng.range(30, 90);
            let h = hits.entry((helper, victim)).or_default();
            h.damage += dmg;
            h.body += 1;
            killer_damage -= dmg;
            assistants.push(players[helper].puuid.clone());
            round_assists[helper] += 1;
        }
        // Hit mix: roughly a fifth to a quarter headshots, as in ranked play.
        let headshot = rng.chance(0.3 + 0.15 * players[killer].skill);
        let h = hits.entry((killer, victim)).or_default();
        h.damage += killer_damage;
        if headshot {
            h.head += 1;
            h.body += rng.range(0, 1) as u32;
        } else {
            h.head += rng.chance(0.3) as u32;
            h.body += rng.range(1, 3) as u32;
            h.leg += rng.chance(0.3) as u32;
        }
        if rng.chance(0.4) {
            let back = hits.entry((victim, killer)).or_default();
            back.damage += rng.range(20, 110);
            if rng.chance(0.2) {
                back.head += 1;
            } else {
                back.body += 1;
            }
        }

        // Where everyone stood: the duel happens around the round's focus.
        let spot = if plant.is_some() || rng.chance(0.55) {
            focus_site.1
        } else if rng.chance(0.5) {
            MID
        } else if focus_site.0 == "A" {
            SITE_B
        } else {
            SITE_A
        };
        let killer_pos = near(rng, spot, 900);
        let victim_pos = near(rng, killer_pos, 700);
        let mut locations = Vec::new();
        for i in 0..np {
            if !alive[i] {
                continue;
            }
            let pos = if i == killer {
                killer_pos
            } else if i == victim {
                victim_pos
            } else {
                near(rng, spot, 2500)
            };
            let view = (victim_pos.1 - killer_pos.1).atan2(victim_pos.0 - killer_pos.0);
            locations.push(json!({
                "puuid": players[i].puuid,
                "viewRadians": if i == killer { (view * 100.0).round() / 100.0 } else { rng.range(0, 628) as f64 / 100.0 },
                "location": loc(pos),
            }));
        }
        kills[killer].push(json!({
            "timeSinceGameStartMillis": *game_ms + t,
            "timeSinceRoundStartMillis": t,
            "killer": players[killer].puuid,
            "victim": players[victim].puuid,
            "victimLocation": loc(victim_pos),
            "assistants": assistants,
            "playerLocations": locations,
            "finishingDamage": {
                "damageType": "Weapon",
                "damageItem": weapon_for(loadout[killer]),
                "isSecondaryFireMode": false
            }
        }));
        alive[victim] = false;
        round_kills[killer] += 1;
        players[killer].kills += 1;
        players[victim].deaths += 1;
        last_killer = Some(killer);
        t += if rng.chance(0.4) {
            rng.range(600, 3_500)
        } else {
            rng.range(3_000, 14_000)
        };
    }

    // Who won, and how.
    let atk_left = team_alive(&alive, attackers, players);
    let def_left = team_alive(&alive, defenders, players);
    let mut defuse: Option<(usize, i64)> = None;
    let (winner, result, code) = if ended_by == "detonate" {
        (attackers, "Bomb detonated", "Detonate")
    } else if ended_by == "time" {
        (defenders, "Round timer expired", "")
    } else if def_left.is_empty() {
        (attackers, "Eliminated", "Elimination")
    } else if let Some((_, at, _, _)) = plant {
        if rng.chance(0.85) {
            let defuser = def_left[rng.index(def_left.len())];
            defuse = Some((defuser, (t + 7_000).min(at + 44_000)));
            (defenders, "Bomb defused", "Defuse")
        } else {
            (attackers, "Bomb detonated", "Detonate")
        }
    } else {
        (defenders, "Eliminated", "Elimination")
    };
    let _ = atk_left;

    let winners_lost = (0..np).any(|i| players[i].team == winner && !alive[i]);
    let ceremony = if round_kills.contains(&5) {
        "CeremonyAce"
    } else if !winners_lost {
        "CeremonyFlawless"
    } else {
        "CeremonyDefault"
    };

    // Scores, credits and the players' rounds.
    let mut player_stats = Vec::new();
    for i in 0..np {
        let damage: Vec<Value> = (0..np)
            .filter_map(|j| hits.get(&(i, j)).map(|h| (j, h)))
            .map(|(j, h)| {
                json!({ "receiver": players[j].puuid, "damage": h.damage,
                        "legshots": h.leg, "bodyshots": h.body, "headshots": h.head })
            })
            .collect();
        let dealt: i64 = (0..np).filter_map(|j| hits.get(&(i, j))).map(|h| h.damage).sum();
        let objective = plant.is_some_and(|(p, ..)| p == i) || defuse.is_some_and(|(d, _)| d == i);
        let score = dealt + 70 * round_kills[i] as i64 + 25 * round_assists[i] as i64 + 50 * objective as i64;
        let p = &mut players[i];
        p.score += score;
        p.assists += round_assists[i];
        let won = p.team == winner;
        p.credits += if won {
            3000
        } else {
            1900 + 500 * loss_streak.get(p.team).copied().unwrap_or(0).min(2) as i64
        };
        p.credits += 200 * round_kills[i] as i64;
        if plant.is_some() && p.team == attackers {
            p.credits += 300;
        }
        p.credits = p.credits.min(9000);
        p.kept = if alive[i] {
            (loadout[i] as f64 * 0.75) as i64
        } else {
            0
        };
        player_stats.push(json!({
            "puuid": p.puuid,
            "kills": kills[i],
            "damage": damage,
            "score": score,
            "economy": {
                "loadoutValue": loadout[i],
                "weapon": weapon_for(loadout[i]),
                "armor": if loadout[i] >= 2000 { "armor-heavy" } else if loadout[i] >= 800 { "armor-light" } else { "" },
                "remaining": p.credits,
                "spent": spent[i]
            },
            "ability": null
        }));
    }

    let round_len = defuse.map(|(_, at)| at).unwrap_or(t).max(t) + 7_000;
    let mut round = json!({
        "roundNum": n,
        "roundResult": result,
        "roundCeremony": ceremony,
        "winningTeam": winner,
        "plantSite": "",
        "roundResultCode": code,
        "playerStats": player_stats,
    });
    if let Some((planter, at, site, pos)) = plant {
        round["bombPlanter"] = json!(players[planter].puuid);
        round["plantRoundTime"] = json!(at);
        round["plantSite"] = json!(site);
        round["plantLocation"] = loc(pos);
    }
    if let Some((defuser, at)) = defuse {
        round["bombDefuser"] = json!(players[defuser].puuid);
        round["defuseRoundTime"] = json!(at);
        round["defuseLocation"] = round["plantLocation"].clone();
    }
    *game_ms += round_len + 30_000;
    (round, winner)
}

fn uuid(rng: &mut Rng) -> String {
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        rng.next() as u32,
        rng.next() as u16,
        rng.next() & 0xfff,
        rng.next() & 0xfff,
        rng.next() & 0xffff_ffff_ffff
    )
}

/// One made-up competitive match with the demo player in it.
fn make_match(rng: &mut Rng, k: usize, start_ms: i64) -> Value {
    let mut pool: Vec<&str> = NAMES.to_vec();
    let mut players = Vec::new();
    let your_team = if k.is_multiple_of(2) { "Blue" } else { "Red" };
    let mut used_agents: HashMap<&str, Vec<usize>> = HashMap::new();
    for slot in 0..10 {
        let team = if slot < 5 { "Red" } else { "Blue" };
        let you = slot == if your_team == "Red" { 0 } else { 5 };
        let (name, tag, puuid) = if you {
            (
                "DemoPlayer".to_string(),
                "PP1".to_string(),
                "demo-you".to_string(),
            )
        } else {
            let name = pool.remove(rng.index(pool.len())).to_string();
            let tag = format!("{}", rng.range(100, 9999));
            let puuid = format!("demo-{}", name.to_lowercase());
            (name, tag, puuid)
        };
        let taken = used_agents.entry(team).or_default();
        let agent = if you {
            YOUR_AGENTS[k % YOUR_AGENTS.len()]
        } else {
            loop {
                let a = rng.index(AGENTS.len());
                if !taken.contains(&a) && a != YOUR_AGENTS[k % YOUR_AGENTS.len()] {
                    break a;
                }
            }
        };
        taken.push(agent);
        players.push(Player {
            puuid,
            name,
            tag,
            team,
            agent,
            skill: if you { 1.12 } else { 0.8 + rng.f() * 0.4 },
            credits: 800,
            kept: 0,
            kills: 0,
            deaths: 0,
            assists: 0,
            score: 0,
        });
    }

    let mut rounds = Vec::new();
    let mut wins: HashMap<&str, u32> = HashMap::new();
    let mut streak: HashMap<&'static str, u32> = HashMap::new();
    let mut game_ms = 0i64;
    let mut n = 0u32;
    loop {
        let (r, b) = (
            wins.get("Red").copied().unwrap_or(0),
            wins.get("Blue").copied().unwrap_or(0),
        );
        if (r >= 13 || b >= 13) && r.abs_diff(b) >= 2 {
            break;
        }
        let attackers = if n < 12 {
            "Red"
        } else if n < 24 {
            "Blue"
        } else if (n - 24).is_multiple_of(2) {
            "Red"
        } else {
            "Blue"
        };
        if n == 12 {
            for p in &mut players {
                p.credits = 800;
                p.kept = 0;
            }
        }
        let (round, winner) = play_round(
            rng,
            n,
            &mut players,
            attackers,
            n == 0 || n == 12,
            n >= 24,
            &streak,
            &mut game_ms,
        );
        *wins.entry(winner).or_default() += 1;
        let loser = if winner == "Red" { "Blue" } else { "Red" };
        streak.insert(winner, 0);
        *streak.entry(loser).or_default() += 1;
        rounds.push(round);
        n += 1;
    }

    let red = wins.get("Red").copied().unwrap_or(0);
    let blue = wins.get("Blue").copied().unwrap_or(0);
    json!({
        "matchInfo": {
            "matchId": uuid(rng),
            "mapId": MAPS[k % MAPS.len()],
            "gameLengthMillis": game_ms,
            "gameStartMillis": start_ms,
            "provisioningFlowId": "Matchmaking",
            "isCompleted": true,
            "customGameName": "",
            "queueId": "competitive",
            "gameMode": "/Game/GameModes/Bomb/BombGameMode.BombGameMode_C",
            "isRanked": true,
            "seasonId": "demo-season"
        },
        "players": players.iter().map(|p| json!({
            "puuid": p.puuid, "gameName": p.name, "tagLine": p.tag, "teamId": p.team,
            "partyId": "", "characterId": AGENTS[p.agent].0, "competitiveTier": 12,
            "playerCard": "", "playerTitle": "", "accountLevel": 100,
            "stats": { "score": p.score, "roundsPlayed": n, "kills": p.kills, "deaths": p.deaths,
                       "assists": p.assists, "playtimeMillis": game_ms,
                       "abilityCasts": { "grenadeCasts": 0, "ability1Casts": 0, "ability2Casts": 0, "ultimateCasts": 0 } }
        })).collect::<Vec<_>>(),
        "coaches": [],
        "teams": [
            { "teamId": "Red", "won": red > blue, "roundsPlayed": n, "roundsWon": red, "numPoints": red },
            { "teamId": "Blue", "won": blue > red, "roundsPlayed": n, "roundsWon": blue, "numPoints": blue }
        ],
        "roundResults": rounds
    })
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args
        .next()
        .expect("usage: demo_data <output.js> [matches-folder]");
    let matches_dir = args.next();

    let mut rng = Rng(0x005E_ED0F_D370_u64);
    // 1 December 2026, 20:00 UTC, then one match a day before.
    let latest = 1_764_619_200_000i64;
    let mut stats: Vec<MatchStats> = Vec::new();
    for k in 0..6 {
        let start = latest - k as i64 * 86_400_000 - rng.range(0, 3_600_000);
        let doc = make_match(&mut rng, k, start);
        let text = serde_json::to_string_pretty(&doc).unwrap();
        if let Some(dir) = &matches_dir {
            std::fs::create_dir_all(dir).unwrap();
            let id = doc["matchInfo"]["matchId"].as_str().unwrap();
            std::fs::write(format!("{dir}/{id}.json"), &text).unwrap();
        }
        let m = Match::from_json(&text).unwrap();
        let mismatches = m.check();
        assert!(mismatches.is_empty(), "match {k}: {mismatches:?}");
        let s = m.match_stats();
        let score: Vec<String> = s
            .teams
            .iter()
            .map(|t| format!("{} {}", t.id, t.rounds_won))
            .collect();
        let you = s.player("demo-you").unwrap();
        eprintln!(
            "{:9} {:>15}  {} rounds, first attackers {:?}, you {}-{}-{} ACS {:.0}",
            s.map,
            score.join(" - "),
            s.rounds.len(),
            s.first_attackers.as_deref().unwrap_or("?"),
            you.total.kills,
            you.total.deaths,
            you.total.assists,
            you.total.acs()
        );
        stats.push(s);
    }

    let profile = scouting::player_profile("demo-you", &stats).unwrap();
    let agents: HashMap<&str, &str> = AGENTS.iter().copied().collect();
    let data = json!({
        "note": "Sample data made up by PostPlant's demo_data tool. No real players or matches.",
        "you": "demo-you",
        "agents": agents,
        "matches": stats,
        "profile": profile,
    });
    let json = serde_json::to_string(&data).unwrap();
    let text = if out.ends_with(".json") {
        json
    } else {
        format!(
            "// Sample data for the PostPlant demo, written by PostPlant's demo_data tool.\nwindow.POSTPLANT_DEMO = {json};\n"
        )
    };
    std::fs::write(&out, text).unwrap();
    eprintln!("wrote {out}");
}
