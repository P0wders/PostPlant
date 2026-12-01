//! Shows which Riot APIs your key can reach.
//!
//!     cargo run --example key_check -- [shard] ["Name#TAG"]
//!
//! The key comes from `RIOT_API_KEY` or the `.riot-api-key` file. Checks
//! VAL-CONTENT-V1 and VAL-MATCH-V1 (recent matches, then one match, analyzed
//! with PostPlant), and with a Riot ID also ACCOUNT-V1 and that player's
//! match list. The key itself is never printed.

use postplant::api::{Client, Shard};

fn report<T>(name: &str, result: postplant::Result<T>, ok: impl FnOnce(T) -> String) -> bool {
    match result {
        Ok(v) => {
            println!("  ok    {name}: {}", ok(v));
            true
        }
        Err(e) => {
            println!("  FAIL  {name}: {e}");
            false
        }
    }
}

fn main() -> Result<(), postplant::Error> {
    let mut args = std::env::args().skip(1);
    let shard: Shard = args.next().map(|s| s.parse()).transpose()?.unwrap_or(Shard::Eu);
    let riot_id = args.next();
    let client = Client::load(shard)?;
    println!("Checking your key on the {shard} shard:\n");

    let content_ok = report("VAL-CONTENT-V1 contents", client.content("en-US"), |c| {
        format!("{} names (agents, maps, weapons, …)", c.len())
    });

    let mut sample = None;
    let matches_ok = report(
        "VAL-MATCH-V1 recent matches",
        client.recent_matches("competitive"),
        |ids| {
            let n = ids.len();
            sample = ids.into_iter().next();
            format!("{n} competitive matches played recently on {shard}")
        },
    );
    if let Some(id) = sample {
        report("VAL-MATCH-V1 match details", client.get_match(&id), |m| {
            let s = m.match_stats();
            let score: Vec<String> = s.teams.iter().map(|t| t.rounds_won.to_string()).collect();
            let check = m.check();
            format!(
                "{} {}, {} rounds; PostPlant's totals {}",
                s.map,
                score.join("-"),
                s.rounds.len(),
                if check.is_empty() {
                    "match Riot's".to_string()
                } else {
                    format!("differ from Riot's in {} places", check.len())
                }
            )
        });
    }

    println!();
    match (content_ok, matches_ok) {
        (true, true) => println!("Your key can read VALORANT matches."),
        (true, false) => println!(
            "Your key is valid (VAL-CONTENT-V1 answered) but doesn't include VAL-MATCH-V1, so it can't\n\
             read matches. Development keys don't get VALORANT match data; a production key\n\
             approved for VALORANT does."
        ),
        (false, _) => println!(
            "Riot refused even VAL-CONTENT-V1: the key is probably expired (development keys last\n\
             24 hours) or mistyped. Generate a new one at developer.riotgames.com."
        ),
    }

    if let Some(riot_id) = riot_id {
        let Some((name, tag)) = riot_id.split_once('#') else {
            println!("  (skipped ACCOUNT-V1: give the Riot ID as \"Name#TAG\")");
            return Ok(());
        };
        let mut puuid = None;
        report(
            "ACCOUNT-V1 account by Riot ID",
            client.account_by_riot_id(name, tag),
            |a| {
                let found = format!("found {}#{}", a.game_name, a.tag_line);
                puuid = Some(a.puuid);
                found
            },
        );
        if let Some(puuid) = puuid {
            report("ACCOUNT-V1 active shard", client.active_shard(&puuid), |s| {
                format!("plays on {s}")
            });
            report("VAL-MATCH-V1 match list", client.match_list(&puuid), |l| {
                format!("{} matches", l.len())
            });
        }
    }
    Ok(())
}
