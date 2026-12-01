//! Every round: winner, how it ended, each side's buy, the spike, and clutches.
//!
//!     cargo run --example rounds -- path/to/match.json

use postplant::{Match, Side};

fn main() -> Result<(), postplant::Error> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tests/fixtures/synthetic_swiftplay.json".into());
    let s = Match::open(&path)?.match_stats();
    let name = |puuid: &str| {
        s.player(puuid)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| puuid.to_string())
    };

    for r in &s.rounds {
        let buy = |side| {
            r.side(side)
                .map(|t| format!("{} {} ({})", t.team, t.buy.label(), t.loadout_value))
                .unwrap_or_else(|| "?".into())
        };
        print!(
            "round {:2}: {:4} won by {:16} atk {:24} def {:24}",
            r.number,
            r.winner,
            r.outcome.label(),
            buy(Side::Attack),
            buy(Side::Defense)
        );
        if let Some(p) = &r.plant {
            let who = p.planter.as_deref().map(name).unwrap_or_default();
            print!(
                " plant {} by {} at {:.1}s",
                p.site,
                who,
                p.round_time_ms as f64 / 1000.0
            );
        }
        if let Some(d) = &r.defuse {
            print!(
                ", defused by {}",
                d.defuser.as_deref().map(name).unwrap_or_default()
            );
        }
        println!();
        for c in s.clutches.iter().filter(|c| c.round == r.number) {
            let result = if c.won { "won" } else { "lost" };
            println!(
                "          clutch: {} 1v{} {}",
                name(&c.player),
                c.opponents,
                result
            );
        }
    }

    println!();
    for t in &s.teams {
        println!(
            "{}: attack {}/{}, defense {}/{}, pistols {}/{}",
            t.id,
            t.attack.won,
            t.attack.played,
            t.defense.won,
            t.defense.played,
            t.pistol.won,
            t.pistol.played
        );
    }
    Ok(())
}
