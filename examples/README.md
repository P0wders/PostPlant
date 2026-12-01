# Examples

Each example reads a match-details JSON file. Without an argument they use
the synthetic test match in `tests/fixtures`.

| Example | Shows |
|---|---|
| `quick_start` | The scoreboard: K-D-A, ACS, ADR, KAST, HS %, first kills and deaths, attack and defense ACS, and any totals that differ from Riot's |
| `rounds` | Every round: winner, how it ended, each side's buy, the spike, clutches; each team's attack, defense and pistol record |
| `kills_csv` | Every kill as CSV with killer and victim positions, for heatmaps |
| `scouting` | Player profiles over a folder of matches: record per map and agent, averages, plant sites |
| `download` | Saves a player's recent matches from Riot's API into `matches/` and prints their line from each, plus any totals that differ from Riot's. Needs `RIOT_API_KEY` with VALORANT access |

```powershell
cargo run --example quick_start -- matches\my-match.json
```
