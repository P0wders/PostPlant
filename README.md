# PostPlant

Match statistics for VALORANT in Rust, computed from Riot's match-details
JSON.

It turns one match document into the numbers a team analyst works with:

- **Scoreboard:** K/D/A, ACS, ADR, KAST, headshot rate, first kills and deaths, trades, multi-kills and clutches, split by attack and defense.
- **Rounds and economy:** how each round ended, each team's loadout, spend and buy (pistol, eco, semi-eco, semi-buy, full buy), plants and defuses with their site, time and position.
- **Kills with positions:** every kill with where the killer and the victim stood and where the killer looked: the data for kill and death heatmaps on the minimap.
- **Scouting across many matches:** per player, records per map and agent, averages, attack and defense win rates per map, and which sites their team plants.

```rust
let stats = postplant::Match::open("match.json")?.match_stats();
for p in &stats.players {
    let t = &p.total;
    println!("{:16} {}-{}-{}  ACS {:.0}  ADR {:.0}  KAST {:.0}%", p.name, t.kills, t.deaths, t.assists, t.acs(), t.adr(), t.kast() * 100.0);
}
```

- **Checked.** `Match::check` compares the totals Riot reports for each player (kills, deaths, assists, score, rounds) and team (rounds won) with what PostPlant computes from the rounds.
- **Official API.** `postplant::api` fetches accounts, match lists and matches with your Riot API key, waiting out rate limits. Saved documents can be analyzed offline.
- **Pure Rust.** Depends only on `serde`, `serde_json` and `thiserror` (plus `ureq` for the API client, which you can turn off).

## Contents

- [Where match data comes from](#where-match-data-comes-from)
- [Installation](#installation)
- [Quick start](#quick-start)
- [What the stats contain](#what-the-stats-contain)
- [Definitions](#definitions)
- [Names and the minimap](#names-and-the-minimap)
- [Examples](#examples)
- [Status](#status)
- [License](#license)

## Where match data comes from

VALORANT has no demo files. The only record of a match is the document Riot's
servers return for it, which has every round's kills (with every player's
position at that moment), damage, economy, plant and defuse, but no positions
over time. So PostPlant cannot do what a Counter-Strike demo parser does with
grenade flights, 2D replays or aim.

PostPlant gets that document from **Riot's official API** with an API key
(`postplant::api`, feature `riot-api`, on by default), or reads one you saved
earlier with `Match::open` / `Match::from_json`.

### Fetching matches with an API key

```rust
use postplant::api::{Client, Shard};

let client = Client::load(Shard::Eu)?;                     // RIOT_API_KEY, or the .riot-api-key file
let player = client.account_by_riot_id("Name", "TAG")?;    // ACCOUNT-V1
for entry in client.match_list(&player.puuid)?.iter().take(20) {   // VAL-MATCH-V1, newest first
    let stats = client.get_match(&entry.match_id)?.match_stats();
    // or client.save_match(&entry.match_id, "matches")? to keep the JSON
}
```

| Method | Endpoint |
|---|---|
| `account_by_riot_id`, `account_by_puuid` | `ACCOUNT-V1`: Riot ID ⇄ PUUID |
| `active_shard` | `ACCOUNT-V1`: the VALORANT shard a player plays on |
| `match_list` | `VAL-MATCH-V1`: a player's matches, newest first |
| `get_match`, `match_json`, `save_match` | `VAL-MATCH-V1`: one match |
| `recent_matches` | `VAL-MATCH-V1`: recent match IDs in a queue |
| `content`, `content_json` | `VAL-CONTENT-V1`: agent, map and weapon names |

### Using the daily development key

The key on your [Developer Portal](https://developer.riotgames.com) dashboard
expires 24 hours after it's generated. PostPlant is built around that:

1. Create a file named `.riot-api-key` in your project folder (it's in
   `.gitignore`, so it never gets committed) and paste the key into it:

   ```text
   RGAPI-xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx
   ```

2. Each day, regenerate the key on the portal and paste the new one over the
   old. Nothing needs rebuilding: `Client::load` reads the file each time a
   program starts, and a program that is already running reads it again as
   soon as Riot rejects the old key.

`Client::load` looks for the key in this order: the `RIOT_API_KEY`
environment variable, the file named by `RIOT_API_KEY_FILE`, then
`.riot-api-key` in the current folder. `Client::set_key` swaps the key by
hand, for every clone of the client.

Then, from the command line, save a player's last 20 matches to `matches/`
and print their line from each:

```powershell
cargo run --example download -- "Name#TAG"
```

Things to know:

- **Rate limits are handled for you.** A development key allows 20 requests per second and 100 per 2 minutes; requests are paced to stay under that. When Riot's `X-App-Rate-Limit` header reports other limits (a production key's), those are used instead. Matches already downloaded aren't requested again by the example, so re-running it is cheap.
- **What the key reaches is Riot's decision.** If `ACCOUNT-V1` works but `VAL-*` requests answer HTTP 403 with a fresh key, the key doesn't include them: the portal lists the APIs each key can use. A 403 on everything usually means the key expired.
- Riot expects players to opt in through Riot Sign-On before a public product reads their matches.
- Shards are `ap`, `br`, `eu`, `kr`, `latam`, `na` and `esports`. `active_shard` tells you a player's shard; `Client::with_shard` switches to it.
- When Riot answers HTTP 429 anyway, requests wait for `Retry-After` and try again, up to 4 attempts. Server errors are retried too.
- The key is only sent in the `X-Riot-Token` header. It never appears in URLs, errors or `Debug` output.
- To only analyze saved files without the HTTP dependency, turn the feature off: `postplant = { git = "https://github.com/P0wders/PostPlant", default-features = false }`.
## Installation

The crate is not on crates.io yet. Add it from GitHub:

```toml
[dependencies]
postplant = { git = "https://github.com/P0wders/PostPlant" }

# Or without the API client, to only analyze saved files:
# postplant = { git = "https://github.com/P0wders/PostPlant", default-features = false }
```

Needs Rust 1.88 or newer (2024 edition with let chains).

## Quick start

```rust
use postplant::{Match, Side};

fn main() -> Result<(), postplant::Error> {
    let m = Match::open("match.json")?;
    let s = m.match_stats();
    println!("{} ({}), {} attacked first", s.map, s.queue, s.first_attackers.as_deref().unwrap_or("?"));

    for t in &s.teams {
        println!("{}: {} (attack {}/{}, defense {}/{})", t.id, t.rounds_won,
            t.attack.won, t.attack.played, t.defense.won, t.defense.played);
    }
    for p in &s.players {
        let t = &p.total;
        println!("{:20} ACS {:.0} (atk {:.0} / def {:.0})  FK {} FD {}  clutches {}/{}",
            p.riot_id(), t.acs(), p.side(Side::Attack).acs(), p.side(Side::Defense).acs(),
            t.first_kills, t.first_deaths, t.clutches_won, t.clutches_won + t.clutches_lost);
    }
    for r in &s.rounds {
        let buy = |side| r.side(side).map(|t| t.buy.label()).unwrap_or("?");
        println!("round {:2}: {} won ({}); attack {} vs defense {}",
            r.number, r.winner, r.outcome.label(), buy(Side::Attack), buy(Side::Defense));
    }

    for x in m.check() {
        eprintln!("{} {}: Riot says {}, computed {}", x.who, x.field, x.reported, x.computed);
    }
    Ok(())
}
```

This is the scoreboard of the synthetic test match (`tests/fixtures`), from
the `quick_start` example:

| Player | Team | K-D-A | ACS | ADR | KAST | HS % | FK-FD |
|---|---|--:|--:|--:|--:|--:|--:|
| Alpha#EU1 | Red | 3-2-0 | 136 | 98 | 80 % | 50 % | 2-1 |
| Charlie#EU3 | Blue | 2-2-0 | 76 | 66 | 80 % | 33 % | 1-2 |
| Bravo#EU2 | Red | 1-1-1 | 52 | 28 | 80 % | 33 % | 0-0 |
| Delta#EU4 | Blue | 1-2-0 | 30 | 24 | 80 % | 0 % | 0-0 |

## What the stats contain

`Match::match_stats()` returns a `MatchStats`:

| Field | Contains |
|---|---|
| `players` | `PlayerStats` per player: Riot ID, team, agent, rank tier, party, ability casts, and three `Line`s of counters: `total`, `attack`, `defense` |
| `teams` | `TeamStats`: rounds won, attack, defense and pistol records, and the record per buy type |
| `rounds` | `RoundStats`: winner, `Outcome`, ceremony, attacking team, plant and defuse, each team's `TeamRound` (side, buy, loadout, spend, kills) and each player's `PlayerRound` |
| `kills` | `KillEvent`: round, time, killer, victim, assistants, weapon or ability, killer and victim positions, first kill, trade, team kill |
| `clutches` | `Clutch`: round, player, number of opponents, won or lost |
| `half_length`, `first_attackers` | How sides were told apart (see below) |

A `Line` holds rounds, kills, deaths, assists, score, damage dealt and
received, head, body and leg hits, KAST rounds, first kills and deaths, trade
kills and traded deaths, multi-kills, clutches, plants, defuses, credits spent
and loadout value, with `acs()`, `adr()`, `kpr()`, `kast()`,
`headshot_rate()`, `kd()`, `plus_minus()` and `first_kill_diff()`.

For many matches, `postplant::match_stats_dir` reads a folder of JSON files,
and `scouting::profiles` / `scouting::player_profile` combine them into
`PlayerProfile`s.

All types implement `serde::Serialize` and `Deserialize`, so computed stats
can be saved as JSON.

## Definitions

- **ACS**: combat score per round, as the game shows it.
- **ADR**: damage dealt to enemies per round (damage to teammates and yourself is left out).
- **KAST**: share of rounds with a kill, an assist, survival or a traded death.
- **Trade**: killing an enemy within 5 seconds (`stats::TRADE_WINDOW_MS`) of that enemy killing a teammate. The teammate's death counts as traded.
- **First kill / first death**: the round's first kill between opposing players. Deaths no player caused (spike, falls) are deaths but not kills.
- **Clutch**: the moment a team is down to one living player while the other team still has players alive. Won when that team wins the round. In a 1v1 reached from a 1v2, both players are in a clutch.
- **Buy**: the first round of each half is a pistol round. Otherwise, by the team's average loadout value per player: under 1,000 credits eco, under 2,000 semi-eco, under 4,000 semi-buy, otherwise full buy.
- **Sides**: the document doesn't say who attacks. PostPlant uses the mode's half length (12 rounds, 4 in Swiftplay, 3 in Spike Rush; overtime swaps every round) and checks it against who planted and defused, which also tells which team attacked first.

## Names and the minimap

Documents carry IDs, not names. Map paths are turned into names directly
(`/Game/Maps/Bonsai/Bonsai` is Split). For agents, weapons and everything
else, load a `Content` from Riot's `VAL-CONTENT-V1` response or from a
community content API such as `https://valorant-api.com/v1/agents`:

```rust
let content = postplant::Content::from_json(&std::fs::read_to_string("contents.json")?)?;
println!("{}", content.name_or_id(&player.agent));
```

Positions are in world units. `maps::MinimapTransform` places them on a
map's minimap image, using the four numbers each map has in
`https://valorant-api.com/v1/maps` (`xMultiplier`, `yMultiplier`,
`xScalarToAdd`, `yScalarToAdd`).

## Examples

See [`examples/README.md`](examples/README.md).

```powershell
cargo run --example quick_start -- path\to\match.json
```

## Status

- Tested on a hand-made 2v2 Swiftplay match (`tests/fixtures/synthetic_swiftplay.json`) whose every number is worked out by hand: scoreboard, trades, clutches, sides, buys, plants and defuses.
- The API client is tested against a local test server (URLs, key header, Riot ID encoding, rate-limit retries, error messages), but **has not been run against Riot's servers yet**: that needs an approved key.
- **Not yet checked against real matches.** The model follows Riot's documented `MatchDto`. Run `Match::check` and the `quick_start` example on your first real documents: any total that differs from Riot's shows there.

## License

Apache-2.0.
