//! Every kill as CSV, with where the killer and the victim stood: the data
//! behind a kill and death heatmap.
//!
//!     cargo run --example kills_csv -- path/to/match.json > kills.csv
//!
//! Positions are in world units. To place them on a minimap image, use
//! `postplant::maps::MinimapTransform` with the map's numbers.

use postplant::Match;

fn main() -> Result<(), postplant::Error> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tests/fixtures/synthetic_swiftplay.json".into());
    let s = Match::open(&path)?.match_stats();
    let name = |puuid: &str| s.player(puuid).map(|p| p.name.clone()).unwrap_or_default();
    let xy = |p: Option<postplant::stats::Position>| {
        p.map(|p| format!("{},{}", p.x, p.y))
            .unwrap_or_else(|| ",".into())
    };

    println!("round,time_s,killer,victim,killer_side,weapon,first,trade,killer_x,killer_y,victim_x,victim_y");
    for k in &s.kills {
        println!(
            "{},{:.1},{},{},{},{},{},{},{},{}",
            k.round,
            k.round_time_ms as f64 / 1000.0,
            k.killer.as_deref().map(name).unwrap_or_default(),
            name(&k.victim),
            k.killer_side.map(|s| s.label()).unwrap_or(""),
            k.damage_item,
            k.first,
            k.trade,
            xy(k.killer_position),
            xy(k.victim_position),
        );
    }
    Ok(())
}
