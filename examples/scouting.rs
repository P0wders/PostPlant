//! Player profiles over every match in a folder: record per map and agent,
//! averages, attack and defense, and where their team plants.
//!
//!     cargo run --example scouting -- path/to/folder/of/matches
//!
//! Pass `--content contents.json` to show agent names instead of IDs
//! (Riot's VAL-CONTENT-V1 response, or valorant-api.com's agents list).

use postplant::{Content, scouting};

fn main() -> Result<(), postplant::Error> {
    let mut args = std::env::args().skip(1);
    let mut dir = "tests/fixtures".to_string();
    let mut content = Content::new();
    while let Some(a) = args.next() {
        if a == "--content" {
            let path = args.next().expect("--content needs a file");
            content.extend_json(&std::fs::read_to_string(path)?)?;
        } else {
            dir = a;
        }
    }

    let mut matches = Vec::new();
    for (path, stats) in postplant::match_stats_dir(&dir)? {
        match stats {
            Ok(s) => matches.push(s),
            Err(e) => eprintln!("skipped {}: {e}", path.display()),
        }
    }
    println!("{} matches\n", matches.len());

    for p in scouting::profiles(&matches) {
        let t = &p.total;
        println!(
            "{}#{}: {} matches, {} won  |  ACS {:.0}  ADR {:.0}  KAST {:.0}%  K/D {:.2}",
            p.name,
            p.tag,
            p.matches.played,
            p.matches.won,
            t.acs(),
            t.adr(),
            t.kast() * 100.0,
            t.kd()
        );
        println!(
            "  attack ACS {:.0} | defense ACS {:.0}",
            p.attack.acs(),
            p.defense.acs()
        );
        for (map, r) in &p.maps {
            println!("  {map:10} {}-{}", r.won, r.lost());
        }
        for (agent, r) in &p.agents {
            println!("  {:10} {}-{}", content.name_or_id(agent), r.won, r.lost());
        }
        if !p.plant_sites.is_empty() {
            let sites: Vec<String> = p.plant_sites.iter().map(|(s, n)| format!("{s}: {n}")).collect();
            println!("  team plants: {}", sites.join(", "));
        }
        println!();
    }
    Ok(())
}
