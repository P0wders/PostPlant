//! The scoreboard of a match, with attack and defense splits.
//!
//!     cargo run --example quick_start -- path/to/match.json
//!
//! Without an argument it reads the test fixture.

use postplant::{Match, Side};

fn main() -> Result<(), postplant::Error> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tests/fixtures/synthetic_swiftplay.json".into());
    let m = Match::open(&path)?;
    let s = m.match_stats();

    let score: Vec<String> = s
        .teams
        .iter()
        .map(|t| format!("{} {}", t.id, t.rounds_won))
        .collect();
    println!("{} on {} ({}): {}", s.match_id, s.map, s.queue, score.join(" – "));
    if let Some(first) = &s.first_attackers {
        println!("{first} attacked first; {} rounds per half", s.half_length);
    }
    println!();

    let mut players: Vec<_> = s.players.iter().collect();
    players.sort_by(|a, b| b.total.acs().total_cmp(&a.total.acs()));
    println!(
        "{:20} {:5} {:>8} {:>5} {:>5} {:>5} {:>5} {:>5} {:>7} {:>7}",
        "player", "team", "K-D-A", "ACS", "ADR", "KAST", "HS%", "FK-FD", "ACS atk", "ACS def"
    );
    for p in players {
        let t = &p.total;
        println!(
            "{:20} {:5} {:>8} {:5.0} {:5.0} {:4.0}% {:4.0}% {:>5} {:7.0} {:7.0}",
            p.riot_id(),
            p.team,
            format!("{}-{}-{}", t.kills, t.deaths, t.assists),
            t.acs(),
            t.adr(),
            t.kast() * 100.0,
            t.headshot_rate() * 100.0,
            format!("{}-{}", t.first_kills, t.first_deaths),
            p.side(Side::Attack).acs(),
            p.side(Side::Defense).acs(),
        );
    }

    let mismatches = m.check();
    if !mismatches.is_empty() {
        eprintln!("\n{} totals differ from Riot's:", mismatches.len());
        for x in mismatches {
            eprintln!(
                "  {} {}: reported {}, computed {}",
                x.who, x.field, x.reported, x.computed
            );
        }
    }
    Ok(())
}
