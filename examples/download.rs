//! Downloads a player's recent matches from Riot's API, then prints their line
//! from each one.
//!
//!     cargo run --example download -- "Name#TAG" [count] [shard] [folder]
//!
//! The key comes from `RIOT_API_KEY`, or else from the `.riot-api-key` file
//! in the current folder: paste each day's development key into that file.
//!
//! Defaults: the last 20 matches, the shard Riot reports for the player, and
//! the `matches/` folder. Matches already in the folder are not downloaded
//! again, which also saves requests against the key's rate limits.

use postplant::Match;
use postplant::api::{Client, Shard};
use std::path::PathBuf;

fn main() -> Result<(), postplant::Error> {
    let mut args = std::env::args().skip(1);
    let riot_id = args.next().unwrap_or_default();
    let Some((name, tag)) = riot_id.split_once('#') else {
        eprintln!("usage: download \"Name#TAG\" [count] [shard] [folder]");
        std::process::exit(2);
    };
    let count: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(20);
    let shard: Option<Shard> = args.next().map(|s| s.parse()).transpose()?;
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "matches".into()));

    // Accounts are on every cluster, so any shard works for the lookup.
    let client = Client::load(shard.unwrap_or(Shard::Eu))?;
    let account = client.account_by_riot_id(name, tag)?;
    let shard = match shard {
        Some(s) => s,
        None => client.active_shard(&account.puuid)?,
    };
    let client = client.with_shard(shard);
    println!("{}#{} plays on {shard}", account.game_name, account.tag_line);

    let list = match client.match_list(&account.puuid) {
        Ok(list) => list,
        Err(e @ postplant::Error::Api { status: 403, .. }) => {
            // The account lookup just worked, so the key itself is valid.
            eprintln!(
                "Riot refused the match list. Your key works for ACCOUNT-V1 but doesn't include \
                 VAL-MATCH-V1: check the APIs it lists on developer.riotgames.com.\n({e})"
            );
            std::process::exit(1);
        }
        Err(e) => return Err(e),
    };
    println!(
        "{} matches in the list, reading the last {}\n",
        list.len(),
        count.min(list.len())
    );

    for entry in list.iter().take(count) {
        let path = dir.join(format!("{}.json", entry.match_id));
        let fresh = !path.exists();
        if fresh {
            client.save_match(&entry.match_id, &dir)?;
        }
        let m = Match::open(&path)?;
        let s = m.match_stats();
        let score: Vec<String> = s.teams.iter().map(|t| t.rounds_won.to_string()).collect();
        print!(
            "{} {:10} {:12} {:7}",
            if fresh { "new " } else { "have" },
            s.map,
            if s.queue.is_empty() { "custom" } else { &s.queue },
            score.join("-"),
        );
        if let Some(p) = s.player(&account.puuid) {
            let t = &p.total;
            let won = s.team(&p.team).is_some_and(|t| t.won);
            print!(
                "  {} {:>2}-{:>2}-{:>2}  ACS {:3.0}  ADR {:3.0}  KAST {:3.0}%",
                if won { "W" } else { "L" },
                t.kills,
                t.deaths,
                t.assists,
                t.acs(),
                t.adr(),
                t.kast() * 100.0
            );
        }
        println!();
        let mismatches = m.check();
        if !mismatches.is_empty() {
            println!(
                "     {} totals differ from Riot's, e.g. {:?}",
                mismatches.len(),
                mismatches[0]
            );
        }
    }
    println!("\nsaved in {}", dir.display());
    Ok(())
}
