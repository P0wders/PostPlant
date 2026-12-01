//! Riot's official API, with an API key (feature `riot-api`, on by default).
//!
//! ```no_run
//! use postplant::api::{Client, Shard};
//!
//! let client = Client::load(Shard::Eu)?; // RIOT_API_KEY, or the .riot-api-key file
//! let me = client.account_by_riot_id("Name", "TAG")?;
//! for entry in client.match_list(&me.puuid)?.iter().take(20) {
//!     let stats = client.get_match(&entry.match_id)?.match_stats();
//!     println!("{} {}", stats.map, stats.queue);
//! }
//! # Ok::<(), postplant::Error>(())
//! ```
//!
//! Endpoints used:
//! * `ACCOUNT-V1` (`{cluster}.api.riotgames.com`): Riot ID ⇄ PUUID, and the
//!   VALORANT shard a player plays on.
//! * `VAL-MATCH-V1` (`{shard}.api.riotgames.com`): a player's match list,
//!   match details, recent matches per queue.
//! * `VAL-CONTENT-V1`: names for agents, maps, weapons, … (see [`Content`]).
//!
//! ## Daily (development) keys
//!
//! The key on your Developer Portal dashboard expires every 24 hours. So:
//! * [`Client::load`] reads the key each time a program starts: from the
//!   `RIOT_API_KEY` environment variable, or else from a key file
//!   (`RIOT_API_KEY_FILE`, or `.riot-api-key` in the current folder). Paste
//!   each day's key into the file; nothing needs rebuilding.
//! * When a key file is used and Riot rejects the key (HTTP 401 or 403), the
//!   file is read again: a program that runs for days picks up the new key
//!   as soon as it's in the file. [`Client::set_key`] swaps it by hand.
//! * Requests are paced to stay within the key's rate limits: the
//!   development limits (20 requests per second, 100 per 2 minutes) until
//!   Riot's `X-App-Rate-Limit` header reports the key's own, which are then
//!   used. Clones of a client share the same pacing.
//!
//! **What a development key can reach** is Riot's decision, per game. If a
//! `VAL-*` endpoint answers HTTP 403 while `ACCOUNT-V1` works, the key doesn't
//! include it: check which APIs your key lists on the Developer Portal.
//!
//! When Riot answers HTTP 429 anyway, requests wait for the `Retry-After`
//! time and try again (up to 4 attempts); server errors (HTTP 5xx) are
//! retried too. The key is sent only in the `X-Riot-Token` header, never in
//! URLs, errors or `Debug` output.

use crate::{Content, Error, Match, Result};
use serde::Deserialize;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use ureq::Agent;

/// The VALORANT shard a player's matches are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shard {
    Ap,
    Br,
    Eu,
    Kr,
    Latam,
    Na,
    Esports,
}

impl Shard {
    pub const ALL: [Shard; 7] = [
        Shard::Ap,
        Shard::Br,
        Shard::Eu,
        Shard::Kr,
        Shard::Latam,
        Shard::Na,
        Shard::Esports,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Shard::Ap => "ap",
            Shard::Br => "br",
            Shard::Eu => "eu",
            Shard::Kr => "kr",
            Shard::Latam => "latam",
            Shard::Na => "na",
            Shard::Esports => "esports",
        }
    }

    /// The account cluster closest to the shard.
    pub fn cluster(self) -> Cluster {
        match self {
            Shard::Ap | Shard::Kr => Cluster::Asia,
            Shard::Eu => Cluster::Europe,
            Shard::Br | Shard::Latam | Shard::Na | Shard::Esports => Cluster::Americas,
        }
    }
}

impl std::str::FromStr for Shard {
    type Err = Error;

    fn from_str(s: &str) -> Result<Shard> {
        Shard::ALL
            .into_iter()
            .find(|sh| sh.as_str().eq_ignore_ascii_case(s.trim()))
            .ok_or_else(|| {
                api_err(
                    0,
                    format!("unknown shard {s:?}: use ap, br, eu, kr, latam, na or esports"),
                )
            })
    }
}

impl std::fmt::Display for Shard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where `ACCOUNT-V1` is served. Any cluster answers for any account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cluster {
    Americas,
    Asia,
    Europe,
}

impl Cluster {
    pub fn as_str(self) -> &'static str {
        match self {
            Cluster::Americas => "americas",
            Cluster::Asia => "asia",
            Cluster::Europe => "europe",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub puuid: String,
    #[serde(default)]
    pub game_name: String,
    #[serde(default)]
    pub tag_line: String,
}

/// One match of a player's match list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchListEntry {
    pub match_id: String,
    /// Unix time in milliseconds.
    #[serde(default, rename = "gameStartTimeMillis")]
    pub game_start_millis: i64,
    /// `competitive`, `unrated`, … (empty for custom games).
    #[serde(default, rename = "queueId")]
    pub queue: String,
}

#[derive(Deserialize)]
struct MatchList {
    #[serde(default)]
    history: Vec<MatchListEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecentMatches {
    #[serde(default)]
    match_ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActiveShard {
    active_shard: String,
}

/// The rate limits of a development key: 20 requests per second and 100 per
/// two minutes.
pub const DEVELOPMENT_LIMITS: [(u32, Duration); 2] =
    [(20, Duration::from_secs(1)), (100, Duration::from_secs(120))];

/// The file [`Client::load`] reads the key from when no variable is set.
pub const KEY_FILE: &str = ".riot-api-key";

/// Paces requests so none of the windows (at most `count` requests per
/// `period`) is exceeded.
#[derive(Debug)]
struct RateLimiter {
    windows: Vec<(u32, Duration)>,
    sent: VecDeque<Instant>,
}

impl RateLimiter {
    fn new(windows: &[(u32, Duration)]) -> RateLimiter {
        RateLimiter {
            windows: windows.to_vec(),
            sent: VecDeque::new(),
        }
    }

    /// How long to wait before the next request may go; zero when it may go now.
    fn delay(&mut self, now: Instant) -> Duration {
        let longest = self.windows.iter().map(|w| w.1).max().unwrap_or_default();
        while self
            .sent
            .front()
            .is_some_and(|&t| now.duration_since(t) >= longest)
        {
            self.sent.pop_front();
        }
        let mut wait = Duration::ZERO;
        for &(count, period) in &self.windows {
            let in_window: Vec<&Instant> = self
                .sent
                .iter()
                .filter(|&&t| now.duration_since(t) < period)
                .collect();
            if count > 0 && in_window.len() >= count as usize {
                // The window frees up when its oldest request ages out.
                let oldest = in_window[in_window.len() - count as usize];
                wait = wait.max(period - now.duration_since(*oldest));
            }
        }
        wait
    }
}

/// Parses `X-App-Rate-Limit` (`"20:1,100:120"`: count:seconds pairs).
fn parse_rate_limit(header: &str) -> Option<Vec<(u32, Duration)>> {
    let windows: Option<Vec<_>> = header
        .split(',')
        .map(|w| {
            let (count, secs) = w.trim().split_once(':')?;
            Some((count.parse().ok()?, Duration::from_secs(secs.parse().ok()?)))
        })
        .collect();
    windows.filter(|w| !w.is_empty())
}

/// A client for Riot's API, bound to one API key and one shard.
///
/// Clones share the key (see [`Client::set_key`]) and the rate limiting.
#[derive(Clone)]
pub struct Client {
    agent: Agent,
    key: Arc<RwLock<String>>,
    /// Where the key came from, to read it again when Riot rejects it.
    key_file: Option<PathBuf>,
    limiter: Arc<Mutex<RateLimiter>>,
    shard: Shard,
    /// `https://{shard}.api.riotgames.com`
    platform: String,
    /// `https://{cluster}.api.riotgames.com`
    regional: String,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("shard", &self.shard)
            .field("key", &"<hidden>")
            .finish()
    }
}

fn api_err(status: u16, message: impl Into<String>) -> Error {
    Error::Api {
        status,
        message: message.into(),
    }
}

const ATTEMPTS: u32 = 4;

impl Client {
    /// A client for a key (`RGAPI-…`) and the shard of the players you look up.
    pub fn new(api_key: impl Into<String>, shard: Shard) -> Client {
        let agent: Agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .user_agent("postplant")
            .build()
            .into();
        Client {
            agent,
            key: Arc::new(RwLock::new(api_key.into().trim().to_string())),
            key_file: None,
            limiter: Arc::new(Mutex::new(RateLimiter::new(&DEVELOPMENT_LIMITS))),
            shard,
            platform: format!("https://{}.api.riotgames.com", shard.as_str()),
            regional: format!("https://{}.api.riotgames.com", shard.cluster().as_str()),
        }
    }

    /// A client with the key in the `RIOT_API_KEY` environment variable.
    pub fn from_env(shard: Shard) -> Result<Client> {
        let key = std::env::var("RIOT_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| api_err(0, "RIOT_API_KEY is not set"))?;
        Ok(Client::new(key, shard))
    }

    /// A client with the key in a file (only the key, `RGAPI-…`). When Riot
    /// rejects the key, the file is read again, so a new day's key can be
    /// pasted in while a program runs.
    pub fn from_key_file(path: impl Into<PathBuf>, shard: Shard) -> Result<Client> {
        let path = path.into();
        let key = read_key_file(&path)?;
        let mut c = Client::new(key, shard);
        c.key_file = Some(path);
        Ok(c)
    }

    /// The key from wherever it is: the `RIOT_API_KEY` variable if set, else
    /// the file named by `RIOT_API_KEY_FILE`, else `.riot-api-key` in the
    /// current folder.
    pub fn load(shard: Shard) -> Result<Client> {
        if std::env::var("RIOT_API_KEY").is_ok_and(|k| !k.trim().is_empty()) {
            return Client::from_env(shard);
        }
        let path = std::env::var_os("RIOT_API_KEY_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(KEY_FILE));
        Client::from_key_file(&path, shard).map_err(|_| {
            api_err(
                0,
                format!(
                    "no API key: set RIOT_API_KEY, or put the key from developer.riotgames.com in {}",
                    path.display()
                ),
            )
        })
    }

    /// Replaces the key, for this client and its clones (a new day's key).
    pub fn set_key(&self, api_key: impl Into<String>) {
        *self.key.write().unwrap_or_else(|e| e.into_inner()) = api_key.into().trim().to_string();
    }

    /// Paces requests by these windows (count per period) instead of the
    /// development limits, until Riot's headers report the key's own.
    pub fn with_rate_limits(self, windows: &[(u32, Duration)]) -> Client {
        *self.limiter.lock().unwrap_or_else(|e| e.into_inner()) = RateLimiter::new(windows);
        self
    }

    /// The same key, rate limiting and key file on another shard.
    pub fn with_shard(&self, shard: Shard) -> Client {
        Client {
            shard,
            platform: format!("https://{}.api.riotgames.com", shard.as_str()),
            regional: format!("https://{}.api.riotgames.com", shard.cluster().as_str()),
            ..self.clone()
        }
    }

    fn key(&self) -> String {
        self.key.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Waits until the rate limits allow another request, and counts it.
    fn pace(&self) {
        loop {
            let wait = {
                let mut l = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
                let now = Instant::now();
                let wait = l.delay(now);
                if wait.is_zero() {
                    l.sent.push_back(now);
                }
                wait
            };
            if wait.is_zero() {
                return;
            }
            std::thread::sleep(wait);
        }
    }

    /// Adopts the limits Riot reports for the key.
    fn learn_limits(&self, header: Option<&str>) {
        if let Some(windows) = header.and_then(parse_rate_limit) {
            let mut l = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
            if l.windows != windows {
                l.windows = windows;
            }
        }
    }

    /// After a rejected key: the key file's content, if it holds a different key.
    fn newer_key_from_file(&self) -> Option<String> {
        let key = read_key_file(self.key_file.as_ref()?).ok()?;
        (key != self.key()).then_some(key)
    }

    /// Sends requests to other hosts (a proxy, or a test server).
    pub fn with_hosts(mut self, platform: impl Into<String>, regional: impl Into<String>) -> Client {
        self.platform = platform.into().trim_end_matches('/').to_string();
        self.regional = regional.into().trim_end_matches('/').to_string();
        self
    }

    pub fn shard(&self) -> Shard {
        self.shard
    }

    /// `ACCOUNT-V1`: the account for a Riot ID (`game_name#tag_line`).
    pub fn account_by_riot_id(&self, game_name: &str, tag_line: &str) -> Result<Account> {
        let url = format!(
            "{}/riot/account/v1/accounts/by-riot-id/{}/{}",
            self.regional,
            encode(game_name),
            encode(tag_line.trim_start_matches('#'))
        );
        Ok(serde_json::from_str(&self.get(&url)?)?)
    }

    /// `ACCOUNT-V1`: the account for a PUUID.
    pub fn account_by_puuid(&self, puuid: &str) -> Result<Account> {
        let url = format!(
            "{}/riot/account/v1/accounts/by-puuid/{}",
            self.regional,
            encode(puuid)
        );
        Ok(serde_json::from_str(&self.get(&url)?)?)
    }

    /// `ACCOUNT-V1`: the VALORANT shard a player plays on.
    pub fn active_shard(&self, puuid: &str) -> Result<Shard> {
        let url = format!(
            "{}/riot/account/v1/active-shards/by-game/val/by-puuid/{}",
            self.regional,
            encode(puuid)
        );
        let a: ActiveShard = serde_json::from_str(&self.get(&url)?)?;
        a.active_shard.parse()
    }

    /// `VAL-MATCH-V1`: a player's matches, most recent first.
    pub fn match_list(&self, puuid: &str) -> Result<Vec<MatchListEntry>> {
        let url = format!(
            "{}/val/match/v1/matchlists/by-puuid/{}",
            self.platform,
            encode(puuid)
        );
        let mut list: MatchList = serde_json::from_str(&self.get(&url)?)?;
        list.history
            .sort_by_key(|e| std::cmp::Reverse(e.game_start_millis));
        Ok(list.history)
    }

    /// `VAL-MATCH-V1`: IDs of matches played recently in a queue
    /// (`competitive`, `unrated`, …) on this shard.
    pub fn recent_matches(&self, queue: &str) -> Result<Vec<String>> {
        let url = format!(
            "{}/val/match/v1/recent-matches/by-queue/{}",
            self.platform,
            encode(queue)
        );
        let r: RecentMatches = serde_json::from_str(&self.get(&url)?)?;
        Ok(r.match_ids)
    }

    /// `VAL-MATCH-V1`: the match-details document, as Riot sent it.
    pub fn match_json(&self, match_id: &str) -> Result<String> {
        check_match_id(match_id)?;
        self.get(&format!("{}/val/match/v1/matches/{match_id}", self.platform))
    }

    /// `VAL-MATCH-V1`: a match, ready for [`Match::match_stats`].
    pub fn get_match(&self, match_id: &str) -> Result<Match> {
        Match::from_json(&self.match_json(match_id)?)
    }

    /// Downloads a match to `dir/{match_id}.json` (creating `dir`) and returns
    /// the file's path.
    pub fn save_match(&self, match_id: &str, dir: impl AsRef<Path>) -> Result<PathBuf> {
        let json = self.match_json(match_id)?;
        std::fs::create_dir_all(&dir)?;
        let path = dir.as_ref().join(format!("{match_id}.json"));
        std::fs::write(&path, json)?;
        Ok(path)
    }

    /// `VAL-CONTENT-V1`: the raw content document (`locale` like `en-US`).
    pub fn content_json(&self, locale: &str) -> Result<String> {
        self.get(&format!(
            "{}/val/content/v1/contents?locale={}",
            self.platform,
            encode(locale)
        ))
    }

    /// `VAL-CONTENT-V1`: names for the IDs in match documents.
    pub fn content(&self, locale: &str) -> Result<Content> {
        Content::from_json(&self.content_json(locale)?)
    }

    /// A GET with the key, retrying on rate limits and server errors.
    fn get(&self, url: &str) -> Result<String> {
        if self.key().is_empty() {
            return Err(api_err(0, "no API key"));
        }
        for attempt in 1..=ATTEMPTS {
            let last = attempt == ATTEMPTS;
            self.pace();
            let mut resp = match self.agent.get(url).header("X-Riot-Token", &self.key()).call() {
                Ok(r) => r,
                // Network trouble: wait a little and try again.
                Err(_) if !last => {
                    std::thread::sleep(Duration::from_secs(attempt as u64));
                    continue;
                }
                Err(e) => return Err(api_err(0, format!("request failed: {e}"))),
            };
            let status = resp.status().as_u16();
            self.learn_limits(
                resp.headers()
                    .get("x-app-rate-limit")
                    .and_then(|v| v.to_str().ok()),
            );
            if !last
                && (status == 401 || status == 403)
                && let Some(key) = self.newer_key_from_file()
            {
                // A new day's key was pasted into the key file.
                self.set_key(key);
                continue;
            }
            if !last && (status == 429 || status >= 500) {
                let wait = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .unwrap_or(if status == 429 { 10 } else { attempt as u64 })
                    .min(120);
                std::thread::sleep(Duration::from_secs(wait));
                continue;
            }
            let body = resp
                .body_mut()
                .with_config()
                .limit(64 * 1024 * 1024)
                .read_to_string()
                .map_err(|e| api_err(status, format!("reading the response failed: {e}")))?;
            return match status {
                200 => Ok(body),
                400 => Err(api_err(status, "HTTP 400: bad request")),
                401 => Err(api_err(
                    status,
                    "HTTP 401: the API key is missing or malformed (it looks like RGAPI-…)",
                )),
                403 => Err(api_err(
                    status,
                    "HTTP 403: the API key was refused. Development keys expire 24 hours after they \
                     are generated: get a new one at developer.riotgames.com. If the key is fresh, \
                     it doesn't include this endpoint: check the APIs your key lists on the portal",
                )),
                404 => Err(api_err(
                    status,
                    "HTTP 404: not found (wrong Riot ID, match ID or shard?)",
                )),
                429 => Err(api_err(status, "HTTP 429: rate limited; try again later")),
                _ => Err(api_err(status, format!("HTTP {status}"))),
            };
        }
        unreachable!("the last attempt always returns")
    }
}

/// The key in a key file: its first non-empty line, trimmed.
fn read_key_file(path: &Path) -> Result<String> {
    let text = std::fs::read_to_string(path)?;
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .ok_or_else(|| api_err(0, format!("{} holds no key", path.display())))
}

/// Match IDs are UUIDs; anything else is refused before it reaches a URL or
/// a file name.
fn check_match_id(id: &str) -> Result<()> {
    if !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        Ok(())
    } else {
        Err(api_err(0, format!("not a match ID: {id:?}")))
    }
}

/// Percent-encodes a URL path segment or query value.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// Serves canned responses, one per connection, and reports each request's
    /// first line and `X-Riot-Token` header.
    fn serve(responses: Vec<String>) -> (String, mpsc::Receiver<(String, Option<String>)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut token = None;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':')
                        && k.eq_ignore_ascii_case("x-riot-token")
                    {
                        token = Some(v.trim().to_string());
                    }
                }
                tx.send((first.trim().to_string(), token)).unwrap();
                stream.write_all(response.as_bytes()).unwrap();
            }
        });
        (base, rx)
    }

    fn response(status: &str, extra: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
            body.len()
        )
    }

    #[test]
    fn match_list_waits_out_rate_limits() {
        let list = r#"{"puuid":"p","history":[
            {"matchId":"m-old","gameStartTimeMillis":1000,"queueId":"unrated"},
            {"matchId":"m-new","gameStartTimeMillis":2000,"queueId":"competitive"}]}"#;
        let (base, rx) = serve(vec![
            response("429 Too Many Requests", "Retry-After: 0\r\n", ""),
            response("200 OK", "", list),
        ]);
        let client = Client::new("RGAPI-test", Shard::Eu).with_hosts(&base, &base);
        let entries = client.match_list("abc_DEF-123").unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].match_id, "m-new"); // most recent first
        assert_eq!(entries[0].queue, "competitive");
        for _ in 0..2 {
            let (line, token) = rx.recv().unwrap();
            assert_eq!(line, "GET /val/match/v1/matchlists/by-puuid/abc_DEF-123 HTTP/1.1");
            assert_eq!(token.as_deref(), Some("RGAPI-test"));
        }
    }

    #[test]
    fn account_by_riot_id_encodes_the_name() {
        let body = r#"{"puuid":"p1","gameName":"Le Joueur","tagLine":"EUW"}"#;
        let (base, rx) = serve(vec![response("200 OK", "", body)]);
        let client = Client::new("k", Shard::Eu).with_hosts(&base, &base);
        let a = client.account_by_riot_id("Le Joueur", "#EUW").unwrap();
        assert_eq!(a.puuid, "p1");
        let (line, _) = rx.recv().unwrap();
        assert_eq!(
            line,
            "GET /riot/account/v1/accounts/by-riot-id/Le%20Joueur/EUW HTTP/1.1"
        );
    }

    #[test]
    fn forbidden_explains_the_key() {
        let (base, _rx) = serve(vec![response(
            "403 Forbidden",
            "",
            r#"{"status":{"status_code":403}}"#,
        )]);
        let client = Client::new("k", Shard::Na).with_hosts(&base, &base);
        let e = client
            .match_json("4a6c1f5e-12ab-4cde-9f00-0123456789ab")
            .unwrap_err();
        assert!(matches!(e, Error::Api { status: 403, .. }), "{e}");
        assert!(e.to_string().contains("24 hours"));
    }

    #[test]
    fn a_new_key_in_the_key_file_is_picked_up() {
        let dir = std::env::temp_dir().join(format!("postplant-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("key");
        std::fs::write(&file, "# yesterday's key\nRGAPI-old\n").unwrap();
        let (base, rx) = serve(vec![
            response("403 Forbidden", "", ""),
            response("200 OK", "", r#"{"puuid":"p","gameName":"A","tagLine":"B"}"#),
        ]);
        let client = Client::from_key_file(&file, Shard::Eu)
            .unwrap()
            .with_hosts(&base, &base);
        // The key expired; today's key is pasted in while the program runs.
        std::fs::write(&file, "RGAPI-new\n").unwrap();
        assert_eq!(client.account_by_puuid("p").unwrap().puuid, "p");
        assert_eq!(rx.recv().unwrap().1.as_deref(), Some("RGAPI-old"));
        assert_eq!(rx.recv().unwrap().1.as_deref(), Some("RGAPI-new"));
        // Clones share the key.
        assert_eq!(client.clone().key(), "RGAPI-new");
        client.set_key(" RGAPI-manual ");
        assert_eq!(client.with_shard(Shard::Na).key(), "RGAPI-manual");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_refused_key_without_a_key_file_is_not_retried() {
        let (base, rx) = serve(vec![response("403 Forbidden", "", "")]);
        let client = Client::new("RGAPI-old", Shard::Eu).with_hosts(&base, &base);
        assert!(client.account_by_puuid("p").is_err());
        rx.recv().unwrap();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn rate_limiter_windows() {
        let t0 = Instant::now();
        let mut l = RateLimiter::new(&[(2, Duration::from_secs(1)), (3, Duration::from_secs(10))]);
        assert_eq!(l.delay(t0), Duration::ZERO);
        l.sent.push_back(t0);
        l.sent.push_back(t0 + Duration::from_millis(100));
        // Two in the last second: wait until the first is a second old.
        assert_eq!(
            l.delay(t0 + Duration::from_millis(400)),
            Duration::from_millis(600)
        );
        assert_eq!(l.delay(t0 + Duration::from_secs(1)), Duration::ZERO);
        l.sent.push_back(t0 + Duration::from_secs(1));
        // Three in ten seconds: the long window decides.
        assert_eq!(l.delay(t0 + Duration::from_secs(2)), Duration::from_secs(8));
        assert_eq!(l.delay(t0 + Duration::from_secs(10)), Duration::ZERO);
        assert_eq!(l.sent.len(), 2); // the first request aged out
    }

    #[test]
    fn requests_are_paced() {
        let ok = || response("200 OK", "", r#"{"puuid":"p"}"#);
        let (base, _rx) = serve(vec![ok(), ok(), ok()]);
        let client = Client::new("k", Shard::Eu)
            .with_hosts(&base, &base)
            .with_rate_limits(&[(2, Duration::from_millis(300))]);
        let start = Instant::now();
        for _ in 0..3 {
            client.account_by_puuid("p").unwrap();
        }
        assert!(
            start.elapsed() >= Duration::from_millis(300),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn limits_come_from_riots_header() {
        assert_eq!(
            parse_rate_limit("20:1,100:120"),
            Some(vec![
                (20, Duration::from_secs(1)),
                (100, Duration::from_secs(120))
            ])
        );
        assert_eq!(parse_rate_limit(""), None);
        assert_eq!(parse_rate_limit("x:1"), None);

        let (base, _rx) = serve(vec![response(
            "200 OK",
            "X-App-Rate-Limit: 500:10,30000:600\r\n",
            r#"{"puuid":"p"}"#,
        )]);
        let client = Client::new("k", Shard::Eu).with_hosts(&base, &base);
        client.account_by_puuid("p").unwrap();
        let windows = client.limiter.lock().unwrap().windows.clone();
        assert_eq!(
            windows,
            [(500, Duration::from_secs(10)), (30000, Duration::from_secs(600))]
        );
    }

    #[test]
    fn load_reports_where_to_put_the_key() {
        // Only meaningful when the variables are unset, as in CI.
        if std::env::var_os("RIOT_API_KEY").is_none()
            && std::env::var_os("RIOT_API_KEY_FILE").is_none()
            && !Path::new(KEY_FILE).exists()
        {
            let e = Client::load(Shard::Eu).unwrap_err().to_string();
            assert!(e.contains(KEY_FILE) && e.contains("RIOT_API_KEY"), "{e}");
        }
    }

    #[test]
    fn match_ids_are_checked_before_any_request() {
        let client = Client::new("k", Shard::Na).with_hosts("http://127.0.0.1:9", "http://127.0.0.1:9");
        assert!(client.match_json("../../etc").is_err());
        assert!(check_match_id("4a6c1f5e-12ab-4cde-9f00-0123456789ab").is_ok());
        assert!(check_match_id("").is_err());
    }

    #[test]
    fn shards_and_clusters() {
        assert_eq!("EU".parse::<Shard>().unwrap(), Shard::Eu);
        assert!("euw".parse::<Shard>().is_err());
        assert_eq!(Shard::Kr.cluster(), Cluster::Asia);
        assert_eq!(Shard::Latam.cluster(), Cluster::Americas);
        let c = Client::new("RGAPI-secret", Shard::Ap);
        assert_eq!(c.platform, "https://ap.api.riotgames.com");
        assert_eq!(c.regional, "https://asia.api.riotgames.com");
        assert!(!format!("{c:?}").contains("secret"));
    }

    #[test]
    fn percent_encoding() {
        assert_eq!(encode("abc-_.~09"), "abc-_.~09");
        assert_eq!(encode("a b/c#d"), "a%20b%2Fc%23d");
        assert_eq!(encode("é"), "%C3%A9");
    }
}
