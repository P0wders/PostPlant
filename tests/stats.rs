//! Checks the statistics of a hand-made match whose numbers are worked out by
//! hand (tests/fixtures/synthetic_swiftplay.json).
//!
//! The match: Swiftplay on Split, 2v2. Red = Alpha (pA), Bravo (pB);
//! Blue = Charlie (pC), Delta (pD). Red attacks rounds 1–4, Blue round 5.
//! 1. Pistol. Alpha kills Charlie (Bravo assists) at 10 s, Delta trades him
//!    at 12 s, Bravo trades Delta at 14 s. Red wins. Delta was in a 1v2,
//!    Bravo then in a 1v1.
//! 2. Alpha plants A, Charlie kills Alpha then Bravo (2k), then defuses.
//! 3. Nobody dies, time runs out: Blue (defending) wins.
//! 4. Alpha kills Charlie then Delta (2k). Red wins.
//! 5. Pistol. Blue attacks; Charlie plants B, the spike detonates.

use postplant::{Buy, Match, Outcome, Side, scouting};

fn fixture() -> Match {
    Match::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/synthetic_swiftplay.json"
    ))
    .unwrap()
}

#[test]
fn reads_the_document() {
    let m = fixture();
    assert_eq!(m.players.len(), 4);
    assert_eq!(m.round_results.len(), 5);
    assert_eq!(m.map_name(), "Split");
    assert_eq!(m.match_info.queue_id, "swiftplay");
    // `abilityCasts: null` and `ability: null` read as defaults.
    assert_eq!(
        m.player("pC")
            .unwrap()
            .stats
            .as_ref()
            .unwrap()
            .ability_casts
            .grenade_casts,
        0
    );
}

#[test]
fn totals_agree_with_riots() {
    assert_eq!(fixture().check(), vec![]);
}

#[test]
fn sides_are_inferred() {
    let s = fixture().match_stats();
    assert_eq!(s.half_length, 4);
    assert_eq!(s.first_attackers.as_deref(), Some("Red"));
    let attackers: Vec<_> = s.rounds.iter().map(|r| r.attackers.clone().unwrap()).collect();
    assert_eq!(attackers, ["Red", "Red", "Red", "Red", "Blue"]);
}

#[test]
fn scoreboard() {
    let s = fixture().match_stats();
    let p = |id| &s.player(id).unwrap().total;

    let a = p("pA");
    assert_eq!((a.kills, a.deaths, a.assists), (3, 2, 0));
    assert_eq!(a.rounds, 5);
    assert_eq!(a.acs(), 136.0);
    assert_eq!(a.damage, 490);
    assert_eq!(a.adr(), 98.0);
    assert_eq!((a.headshots, a.bodyshots, a.legshots), (4, 4, 0));
    assert_eq!(a.headshot_rate(), 0.5);
    assert_eq!((a.first_kills, a.first_deaths), (2, 1));
    assert_eq!(a.multi_kills, [1, 0, 0, 0]);
    assert_eq!((a.trade_kills, a.traded_deaths), (0, 1));
    assert_eq!(a.plants, 1);
    assert_eq!(a.credits_spent, 10_600);
    assert_eq!(a.damage_received, 150 + 150);

    let b = p("pB");
    assert_eq!((b.kills, b.deaths, b.assists), (1, 1, 1));
    assert_eq!(b.trade_kills, 1);
    assert_eq!((b.clutches_won, b.clutches_lost), (1, 1));

    let c = p("pC");
    assert_eq!((c.kills, c.deaths, c.assists), (2, 2, 0));
    assert_eq!(c.damage, 330);
    assert_eq!((c.headshots, c.bodyshots, c.legshots), (2, 3, 1));
    assert_eq!((c.first_kills, c.first_deaths), (1, 2));
    assert_eq!(c.traded_deaths, 1);
    assert_eq!((c.plants, c.defuses), (1, 1));
    assert_eq!(c.multi_kills, [1, 0, 0, 0]);

    let d = p("pD");
    assert_eq!((d.kills, d.deaths, d.assists), (1, 2, 0));
    assert_eq!(d.trade_kills, 1);
    assert_eq!((d.clutches_won, d.clutches_lost), (0, 2));

    // Everyone had a kill, an assist, survived or was traded in 4 of 5 rounds.
    for id in ["pA", "pB", "pC", "pD"] {
        assert_eq!(p(id).kast_rounds, 4, "{id}");
    }
}

#[test]
fn side_splits() {
    let s = fixture().match_stats();
    let a = s.player("pA").unwrap();
    assert_eq!(a.side(Side::Attack).rounds, 4);
    assert_eq!(a.side(Side::Defense).rounds, 1);
    assert_eq!(a.attack.kills, 3);
    assert_eq!(a.attack.score, 680);
    let c = s.player("pC").unwrap();
    assert_eq!(c.defense.kills, 2);
    assert_eq!(c.defense.defuses, 1);
    assert_eq!(c.attack.plants, 1);
    for p in &s.players {
        let mut sum = p.attack.clone();
        sum.merge(&p.defense);
        assert_eq!(sum, p.total, "{}", p.name);
    }
}

#[test]
fn rounds_and_economy() {
    let s = fixture().match_stats();
    let outcomes: Vec<_> = s.rounds.iter().map(|r| r.outcome.clone()).collect();
    assert_eq!(
        outcomes,
        [
            Outcome::Elimination,
            Outcome::SpikeDefused,
            Outcome::TimeExpired,
            Outcome::Elimination,
            Outcome::SpikeDetonated
        ]
    );
    let buys = |team: &str| -> Vec<Buy> { s.rounds.iter().map(|r| r.team(team).unwrap().buy).collect() };
    use Buy::*;
    assert_eq!(buys("Red"), [Pistol, SemiBuy, SemiEco, FullBuy, Pistol]);
    assert_eq!(buys("Blue"), [Pistol, FullBuy, SemiBuy, Eco, Pistol]);

    let r2 = &s.rounds[1];
    let plant = r2.plant.as_ref().unwrap();
    assert_eq!((plant.site.as_str(), plant.planter.as_deref()), ("A", Some("pA")));
    assert_eq!(r2.defuse.as_ref().unwrap().defuser.as_deref(), Some("pC"));
    assert!(s.rounds[0].plant.is_none());
    assert!(s.rounds[2].plant.is_none());
    assert_eq!(s.rounds[4].plant.as_ref().unwrap().site, "B");
    assert_eq!(r2.team("Red").unwrap().loadout_value, 7_800);
}

#[test]
fn teams() {
    let s = fixture().match_stats();
    let red = s.team("Red").unwrap();
    let blue = s.team("Blue").unwrap();
    assert_eq!((red.rounds_won, blue.rounds_won), (2, 3));
    assert!(blue.won && !red.won);
    assert_eq!(s.winner().unwrap().id, "Blue");
    assert_eq!((red.attack.won, red.attack.played), (2, 4));
    assert_eq!((red.defense.won, red.defense.played), (0, 1));
    assert_eq!((blue.attack.won, blue.attack.played), (1, 1));
    assert_eq!((blue.defense.won, blue.defense.played), (2, 4));
    assert_eq!((red.pistol.won, red.pistol.played), (1, 2));
    assert_eq!(blue.buy(Buy::Eco).played, 1);
    assert_eq!(blue.buy(Buy::Eco).won, 0);
}

#[test]
fn kills_and_clutches() {
    let s = fixture().match_stats();
    assert_eq!(s.kills.len(), 7);
    let first = &s.kills[0];
    assert_eq!(first.killer.as_deref(), Some("pA"));
    assert!(first.first && !first.trade);
    assert_eq!(first.killer_side, Some(Side::Attack));
    assert_eq!(first.killer_position.unwrap().x, 900.0);
    assert_eq!(first.victim_position.unwrap().y, 2000.0);
    assert_eq!(first.assistants, ["pB"]);
    // Delta avenges Charlie, then Bravo avenges Alpha.
    assert!(s.kills[1].trade && s.kills[2].trade);

    let clutches: Vec<_> = s
        .clutches
        .iter()
        .map(|c| (c.round, c.player.as_str(), c.opponents, c.won))
        .collect();
    assert_eq!(
        clutches,
        [
            (1, "pD", 2, false),
            (1, "pB", 1, true),
            (2, "pB", 2, false),
            (4, "pD", 2, false)
        ]
    );
}

#[test]
fn scouting_profiles() {
    let a = fixture().match_stats();
    let mut b = a.clone();
    b.start_ms += 1;
    let profiles = scouting::profiles([&a, &b]);
    assert_eq!(profiles.len(), 4);
    let alpha = scouting::player_profile("pA", [&a, &b]).unwrap();
    assert_eq!((alpha.matches.played, alpha.matches.won), (2, 0));
    assert_eq!(alpha.total.kills, 6);
    assert_eq!(alpha.maps["Split"].played, 2);
    assert_eq!(alpha.plant_sites["A"], 2);
    assert_eq!(alpha.attack_by_map["Split"].won, 4);
    assert!(scouting::player_profile("nobody", [&a]).is_none());
}

#[test]
fn minimal_document() {
    // Only the fields that matter, and no `teams` list.
    let json = r#"{
        "matchInfo": { "matchId": "x", "mapId": "/Game/Maps/Triad/Triad", "queueId": "competitive" },
        "players": [
            { "puuid": "a", "teamId": "Red" },
            { "puuid": "b", "teamId": "Blue" }
        ],
        "roundResults": [ { "roundNum": 0, "winningTeam": "Red", "playerStats": [
            { "puuid": "a", "kills": [ { "timeSinceGameStartMillis": 5000, "timeSinceRoundStartMillis": 3000,
                                         "killer": "a", "victim": "b" } ] },
            { "puuid": "b" }
        ] } ]
    }"#;
    let m = Match::from_json(json).unwrap();
    assert_eq!(m.match_info.queue_id, "competitive");
    assert_eq!(m.map_name(), "Haven");
    let s = m.match_stats();
    assert_eq!(s.half_length, 12);
    assert_eq!(s.kills[0].round_time_ms, 3000);
    assert_eq!(s.kills[0].game_time_ms, 5000);
    assert_eq!(s.player("a").unwrap().total.kills, 1);
    // No `teams` list: the winner comes from the rounds.
    assert_eq!(s.winner().unwrap().id, "Red");
}

#[test]
fn deaths_without_a_killer() {
    let json = r#"{
        "players": [ { "puuid": "a", "teamId": "Red" }, { "puuid": "b", "teamId": "Blue" } ],
        "roundResults": [ { "roundNum": 0, "winningTeam": "Blue", "playerStats": [
            { "puuid": "a", "kills": [ { "timeSinceRoundStartMillis": 1000, "killer": "a", "victim": "a" } ] },
            { "puuid": "b" }
        ] } ]
    }"#;
    let s = Match::from_json(json).unwrap().match_stats();
    let a = &s.player("a").unwrap().total;
    assert_eq!((a.kills, a.deaths, a.first_deaths), (0, 1, 0));
    assert_eq!(s.kills[0].killer, None);
}

#[test]
fn content_names() {
    let riot = r#"{ "characters": [ { "name": "Jett", "id": "ADD6443A-41BD-E414-F6AD-E58D267F4E95" } ],
                    "maps": [ { "name": "Split", "id": "x", "assetPath": "/Game/Maps/Bonsai/Bonsai" } ] }"#;
    let community = r#"{ "status": 200, "data": [ { "uuid": "abc", "displayName": "Sage" } ] }"#;
    let mut c = postplant::Content::from_json(riot).unwrap();
    c.extend_json(community).unwrap();
    assert_eq!(c.name("add6443a-41bd-e414-f6ad-e58d267f4e95"), Some("Jett"));
    assert_eq!(c.name("/Game/Maps/Bonsai/Bonsai"), Some("Split"));
    assert_eq!(c.name("ABC"), Some("Sage"));
    assert_eq!(c.name_or_id("unknown"), "unknown");
}

#[test]
fn minimap() {
    let t = postplant::maps::MinimapTransform {
        x_multiplier: 0.0001,
        y_multiplier: -0.0001,
        x_scalar_to_add: 0.5,
        y_scalar_to_add: 0.5,
    };
    let (x, y) = t.to_unit(postplant::model::Location { x: 1000.0, y: 2000.0 });
    assert!((x - 0.7).abs() < 1e-9 && (y - 0.4).abs() < 1e-9);
}
