use crate::config::{cache_dir, load_config, parse_riot_id, platform_region};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedPlayer {
    pub puuid: String,
    pub riot_id: String,
    pub platform: String,
    pub region: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionMastery {
    pub champion_id: i64,
    pub champion: String,
    pub level: i64,
    pub points: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedMastery {
    fetched_at: u64,
    entries: Vec<ChampionMastery>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StaticIcons {
    pub champion: HashMap<String, String>,
    pub item: HashMap<String, String>,
    pub rune: HashMap<String, String>,
    pub spell: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StaticData {
    #[serde(default)]
    pub fetched_at: u64,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub items: HashMap<String, String>,
    #[serde(default)]
    pub item_gold: HashMap<String, i64>,
    #[serde(default)]
    pub champions: HashMap<String, String>,
    #[serde(default)]
    pub champion_names: HashMap<String, String>,
    #[serde(default)]
    pub runes: HashMap<String, String>,
    #[serde(default)]
    pub rune_ids: HashMap<String, i64>,
    #[serde(default)]
    pub spells: HashMap<String, String>,
    #[serde(default)]
    pub spell_ids: HashMap<String, i64>,
    #[serde(default)]
    pub icons: StaticIcons,
}

struct RateLimiter {
    windows: Vec<(Duration, usize)>,
    stamps: VecDeque<Instant>,
}

impl RateLimiter {
    fn new() -> Self {
        Self {
            windows: vec![
                (Duration::from_secs(1), 18),
                (Duration::from_secs(120), 95),
            ],
            stamps: VecDeque::new(),
        }
    }

    fn wait_duration(&mut self) -> Duration {
        let now = Instant::now();
        let max_span = Duration::from_secs(120);
        while let Some(&front) = self.stamps.front() {
            if now.duration_since(front) >= max_span {
                self.stamps.pop_front();
            } else {
                break;
            }
        }
        let mut wait = Duration::ZERO;
        for &(span, max) in &self.windows {
            let in_window: Vec<Instant> = self
                .stamps
                .iter()
                .copied()
                .filter(|&t| now.duration_since(t) < span)
                .collect();
            if in_window.len() >= max {
                let oldest_relevant = in_window[in_window.len() - max];
                let ready_at = oldest_relevant + span;
                if ready_at > now {
                    wait = wait.max(ready_at - now);
                }
            }
        }
        wait
    }

    fn record(&mut self) {
        self.stamps.push_back(Instant::now());
    }
}

#[derive(Clone)]
pub struct RiotClient {
    http: Client,
    cache_root: PathBuf,
    limiters: Arc<Mutex<HashMap<String, Arc<Mutex<RateLimiter>>>>>,
    account_memo: Arc<Mutex<HashMap<String, Value>>>,
    static_memo: Arc<Mutex<Option<StaticData>>>,
}

impl Default for RiotClient {
    fn default() -> Self {
        Self::new()
    }
}

impl RiotClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("lol-coach-desktop/0.4.0")
            .build()
            .expect("failed to build HTTP client");
        Self {
            http,
            cache_root: cache_dir(),
            limiters: Arc::new(Mutex::new(HashMap::new())),
            account_memo: Arc::new(Mutex::new(HashMap::new())),
            static_memo: Arc::new(Mutex::new(None)),
        }
    }

    async fn acquire(&self, host: &str) {
        let limiter = {
            let mut map = self.limiters.lock().await;
            map.entry(host.to_string())
                .or_insert_with(|| Arc::new(Mutex::new(RateLimiter::new())))
                .clone()
        };
        loop {
            let wait = {
                let mut guard = limiter.lock().await;
                let w = guard.wait_duration();
                if w.is_zero() {
                    guard.record();
                    return;
                }
                w
            };
            tokio::time::sleep(wait + Duration::from_millis(10)).await;
        }
    }

    pub async fn request(
        &self,
        host: &str,
        pathname: &str,
        query: &[(&str, String)],
        allow_404: bool,
    ) -> Result<Option<Value>, String> {
        let cfg = load_config();
        if cfg.api_key.is_empty() {
            return Err("No Riot API key configured. Open Settings to enter your Riot API key (development or Personal API key).".to_string());
        }

        let mut url = url::Url::parse(&format!("https://{}.api.riotgames.com{}", host, pathname))
            .map_err(|e| format!("Invalid Riot URL: {e}"))?;
        {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in query {
                if !v.is_empty() {
                    pairs.append_pair(k, v);
                }
            }
        }

        for attempt in 0..5u32 {
            self.acquire(host).await;
            let resp = match self
                .http
                .get(url.clone())
                .header("X-Riot-Token", &cfg.api_key)
                .send()
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    if attempt < 2 {
                        tokio::time::sleep(Duration::from_millis(500 * (attempt as u64 + 1))).await;
                        continue;
                    }
                    return Err(format!("Network error reaching Riot API ({host}): {err}"));
                }
            };

            let status = resp.status().as_u16();
            if resp.status().is_success() {
                let json = resp
                    .json::<Value>()
                    .await
                    .map_err(|e| format!("Failed to parse Riot API response: {e}"))?;
                return Ok(Some(json));
            }
            if status == 404 && allow_404 {
                return Ok(None);
            }
            if status == 429 && attempt < 4 {
                let retry_after = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(1u64 << attempt);
                tokio::time::sleep(Duration::from_secs(retry_after.min(120))).await;
                continue;
            }
            if status >= 500 && attempt < 2 {
                tokio::time::sleep(Duration::from_secs(attempt as u64 + 1)).await;
                continue;
            }
            return Err(describe_status(status, pathname));
        }

        Err("Riot API request failed after retries.".to_string())
    }

    fn cache_path(&self, kind: &str, id: &str) -> PathBuf {
        self.cache_root.join(kind).join(format!("{id}.json.gz"))
    }

    fn read_cache<T: for<'de> Deserialize<'de>>(&self, kind: &str, id: &str) -> Option<T> {
        let bytes = fs::read(self.cache_path(kind, id)).ok()?;
        let mut dec = GzDecoder::new(&bytes[..]);
        let mut s = String::new();
        dec.read_to_string(&mut s).ok()?;
        serde_json::from_str(&s).ok()
    }

    fn write_cache<T: Serialize>(&self, kind: &str, id: &str, data: &T) {
        let path = self.cache_path(kind, id);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json_bytes) = serde_json::to_vec(data) {
            let mut enc = GzEncoder::new(Vec::new(), Compression::default());
            if enc.write_all(&json_bytes).is_ok() {
                if let Ok(compressed) = enc.finish() {
                    let _ = fs::write(path, compressed);
                }
            }
        }
    }

    pub async fn verify_connection(&self) -> Value {
        let cfg = load_config();
        let mut status = json!({
            "apiKeyConfigured": !cfg.api_key.is_empty(),
            "defaultRiotId": if cfg.riot_id.is_empty() { Value::Null } else { Value::String(cfg.riot_id.clone()) },
            "defaultPlatform": cfg.platform,
            "apiKeyValid": false,
        });
        if cfg.api_key.is_empty() {
            status["error"] = Value::String("No Riot API key configured yet.".to_string());
            return status;
        }
        match self
            .request(&cfg.platform, "/lol/status/v4/platform-data", &[], false)
            .await
        {
            Ok(_) => {
                status["apiKeyValid"] = Value::Bool(true);
                if !cfg.riot_id.is_empty() {
                    match self.resolve_player(None, None).await {
                        Ok(p) => {
                            status["player"] =
                                Value::String(format!("{} found on {}", p.riot_id, p.platform));
                        }
                        Err(err) => {
                            status["playerError"] = Value::String(err);
                        }
                    }
                }
            }
            Err(err) => {
                status["error"] = Value::String(err);
            }
        }
        status
    }

    pub async fn resolve_player(
        &self,
        riot_id_arg: Option<&str>,
        platform_arg: Option<&str>,
    ) -> Result<ResolvedPlayer, String> {
        let cfg = load_config();
        let id = riot_id_arg
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&cfg.riot_id);
        if id.is_empty() {
            return Err("No Riot ID configured. Open Settings to enter your Riot ID (GameName#TAG).".to_string());
        }
        let platform = platform_arg
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&cfg.platform)
            .to_string();
        let region = platform_region(&platform)
            .ok_or_else(|| format!("Unknown platform \"{platform}\"."))?
            .to_string();

        let (game_name, tag_line) = parse_riot_id(id)?;
        let key = format!("{}#{}", game_name.to_lowercase(), tag_line.to_lowercase());

        let account = {
            let memo = self.account_memo.lock().await;
            memo.get(&key).cloned()
        };

        let account = match account {
            Some(a) => a,
            None => {
                let encoded_name = url::form_urlencoded::byte_serialize(game_name.as_bytes())
                    .collect::<String>()
                    .replace('+', "%20");
                let encoded_tag = url::form_urlencoded::byte_serialize(tag_line.as_bytes())
                    .collect::<String>()
                    .replace('+', "%20");
                let pathname = format!(
                    "/riot/account/v1/accounts/by-riot-id/{}/{}",
                    encoded_name, encoded_tag
                );
                let acc = self
                    .request(&region, &pathname, &[], true)
                    .await?
                    .ok_or_else(|| {
                        format!(
                            "No Riot account found for \"{}#{}\". Check spelling and tag.",
                            game_name, tag_line
                        )
                    })?;
                let mut memo = self.account_memo.lock().await;
                memo.insert(key, acc.clone());
                acc
            }
        };

        let puuid = account["puuid"]
            .as_str()
            .ok_or_else(|| "Riot account response missing puuid.".to_string())?
            .to_string();
        let resolved_name = account["gameName"].as_str().unwrap_or(&game_name);
        let resolved_tag = account["tagLine"].as_str().unwrap_or(&tag_line);

        Ok(ResolvedPlayer {
            puuid,
            riot_id: format!("{}#{}", resolved_name, resolved_tag),
            platform,
            region,
        })
    }

    pub async fn summoner(&self, player: &ResolvedPlayer) -> Result<Value, String> {
        self.request(
            &player.platform,
            &format!("/lol/summoner/v4/summoners/by-puuid/{}", player.puuid),
            &[],
            false,
        )
        .await?
        .ok_or_else(|| "Summoner not found.".to_string())
    }

    pub async fn league_entries(&self, player: &ResolvedPlayer) -> Result<Vec<Value>, String> {
        let v = self
            .request(
                &player.platform,
                &format!("/lol/league/v4/entries/by-puuid/{}", player.puuid),
                &[],
                false,
            )
            .await?
            .unwrap_or(Value::Array(vec![]));
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    pub async fn match_ids(
        &self,
        player: &ResolvedPlayer,
        start: usize,
        count: usize,
        queue: Option<u64>,
    ) -> Result<Vec<String>, String> {
        let mut q = vec![
            ("start", start.to_string()),
            ("count", count.to_string()),
        ];
        if let Some(qid) = queue {
            q.push(("queue", qid.to_string()));
        }
        let v = self
            .request(
                &player.region,
                &format!("/lol/match/v5/matches/by-puuid/{}/ids", player.puuid),
                &q,
                false,
            )
            .await?
            .unwrap_or(Value::Array(vec![]));
        Ok(v.as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn match_data(&self, match_id: &str, region: Option<&str>) -> Result<Value, String> {
        if let Some(cached) = self.read_cache::<Value>("matches", match_id) {
            return Ok(cached);
        }
        let reg = match region {
            Some(r) => r.to_string(),
            None => region_of_match(match_id)?,
        };
        let data = self
            .request(&reg, &format!("/lol/match/v5/matches/{match_id}"), &[], false)
            .await?
            .ok_or_else(|| format!("Match {match_id} not found."))?;
        self.write_cache("matches", match_id, &data);
        Ok(data)
    }

    pub async fn timeline(&self, match_id: &str, region: Option<&str>) -> Result<Value, String> {
        if let Some(cached) = self.read_cache::<Value>("timelines", match_id) {
            return Ok(cached);
        }
        let reg = match region {
            Some(r) => r.to_string(),
            None => region_of_match(match_id)?,
        };
        let data = self
            .request(
                &reg,
                &format!("/lol/match/v5/matches/{match_id}/timeline"),
                &[],
                false,
            )
            .await?
            .ok_or_else(|| format!("Timeline for {match_id} not found."))?;
        self.write_cache("timelines", match_id, &data);
        Ok(data)
    }

    pub async fn live_game(&self, player: &ResolvedPlayer) -> Result<Option<Value>, String> {
        self.request(
            &player.platform,
            &format!("/lol/spectator/v5/active-games/by-summoner/{}", player.puuid),
            &[],
            true,
        )
        .await
    }

    pub async fn champion_masteries(
        &self,
        player: &ResolvedPlayer,
        count: usize,
    ) -> Result<Vec<ChampionMastery>, String> {
        let cache_key = format!("{}-{}", player.platform, player.puuid);
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if let Some(cached) = self.read_cache::<CachedMastery>("mastery", &cache_key) {
            if now_ms.saturating_sub(cached.fetched_at) < 12 * 3600 * 1000 {
                return Ok(cached.entries);
            }
        }
        let raw = self
            .request(
                &player.platform,
                &format!(
                    "/lol/champion-mastery/v4/champion-masteries/by-puuid/{}/top",
                    player.puuid
                ),
                &[("count", count.to_string())],
                true,
            )
            .await?
            .unwrap_or(Value::Array(vec![]));
        let static_data = self.static_data().await;
        let entries: Vec<ChampionMastery> = raw
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| {
                        let cid = m["championId"].as_i64()?;
                        let name = static_data.champions.get(&cid.to_string())?.clone();
                        Some(ChampionMastery {
                            champion_id: cid,
                            champion: name,
                            level: m["championLevel"].as_i64().unwrap_or(0),
                            points: m["championPoints"].as_i64().unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.write_cache(
            "mastery",
            &cache_key,
            &CachedMastery {
                fetched_at: now_ms,
                entries: entries.clone(),
            },
        );
        Ok(entries)
    }

    pub async fn static_data(&self) -> StaticData {
        {
            let memo = self.static_memo.lock().await;
            if let Some(ref s) = *memo {
                return s.clone();
            }
        }
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let cached = self.read_cache::<StaticData>("static", "ddragon-v5");
        if let Some(ref c) = cached {
            if now_ms.saturating_sub(c.fetched_at) < 3 * 24 * 3600 * 1000 && c.version.is_some() {
                let mut memo = self.static_memo.lock().await;
                *memo = Some(c.clone());
                return c.clone();
            }
        }

        match self.fetch_ddragon(now_ms).await {
            Ok(data) => {
                self.write_cache("static", "ddragon-v5", &data);
                let mut memo = self.static_memo.lock().await;
                *memo = Some(data.clone());
                data
            }
            Err(_) => {
                let fallback = cached.unwrap_or_default();
                let mut memo = self.static_memo.lock().await;
                *memo = Some(fallback.clone());
                fallback
            }
        }
    }

    async fn fetch_ddragon(&self, now_ms: u64) -> Result<StaticData, String> {
        let base = "https://ddragon.leagueoflegends.com";
        let versions: Vec<String> = self
            .http
            .get(format!("{base}/api/versions.json"))
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        let version = versions
            .first()
            .cloned()
            .ok_or_else(|| "Empty Data Dragon versions".to_string())?;

        let (items_r, champs_r, runes_r, spells_r) = tokio::join!(
            self.http.get(format!("{base}/cdn/{version}/data/en_US/item.json")).send(),
            self.http.get(format!("{base}/cdn/{version}/data/en_US/champion.json")).send(),
            self.http.get(format!("{base}/cdn/{version}/data/en_US/runesReforged.json")).send(),
            self.http.get(format!("{base}/cdn/{version}/data/en_US/summoner.json")).send(),
        );

        let items_json: Value = items_r.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let champs_json: Value = champs_r.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let runes_json: Value = runes_r.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let spells_json: Value = spells_r.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;

        let mut data = StaticData {
            fetched_at: now_ms,
            version: Some(version),
            ..Default::default()
        };

        if let Some(trees) = runes_json.as_array() {
            for tree in trees {
                if let (Some(id), Some(name), Some(icon)) = (
                    tree["id"].as_i64(),
                    tree["name"].as_str(),
                    tree["icon"].as_str(),
                ) {
                    data.runes.insert(id.to_string(), name.to_string());
                    data.rune_ids.insert(name.to_lowercase(), id);
                    data.icons.rune.insert(name.to_string(), icon.to_string());
                }
                if let Some(slots) = tree["slots"].as_array() {
                    for slot in slots {
                        if let Some(runes) = slot["runes"].as_array() {
                            for rune in runes {
                                if let (Some(id), Some(name), Some(icon)) = (
                                    rune["id"].as_i64(),
                                    rune["name"].as_str(),
                                    rune["icon"].as_str(),
                                ) {
                                    data.runes.insert(id.to_string(), name.to_string());
                                    data.rune_ids.insert(name.to_lowercase(), id);
                                    data.icons.rune.insert(name.to_string(), icon.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(map) = spells_json["data"].as_object() {
            for spell in map.values() {
                if let (Some(key), Some(name), Some(id)) = (
                    spell["key"].as_str(),
                    spell["name"].as_str(),
                    spell["id"].as_str(),
                ) {
                    data.spells.insert(key.to_string(), name.to_string());
                    if let Ok(num) = key.parse::<i64>() {
                        data.spell_ids.insert(name.to_lowercase(), num);
                    }
                    data.icons.spell.insert(name.to_string(), id.to_string());
                }
            }
        }

        if let Some(map) = items_json["data"].as_object() {
            for (id, item) in map {
                if let Some(name) = item["name"].as_str() {
                    data.items.insert(id.clone(), name.to_string());
                    if let Some(total) = item["gold"]["total"].as_i64() {
                        data.item_gold.insert(id.clone(), total);
                    }
                    let is_sr = item["maps"]["11"].as_bool().unwrap_or(false);
                    if !data.icons.item.contains_key(name) || is_sr {
                        data.icons.item.insert(name.to_string(), id.clone());
                    }
                }
            }
        }

        if let Some(map) = champs_json["data"].as_object() {
            for champ in map.values() {
                if let (Some(key), Some(id), Some(name)) = (
                    champ["key"].as_str(),
                    champ["id"].as_str(),
                    champ["name"].as_str(),
                ) {
                    data.champions.insert(key.to_string(), name.to_string());
                    data.champion_names.insert(id.to_string(), name.to_string());
                    data.icons.champion.insert(name.to_string(), id.to_string());
                }
            }
        }

        Ok(data)
    }

    pub async fn get_match_normalized(
        &self,
        match_id: &str,
        region: Option<&str>,
    ) -> Result<Value, String> {
        let (mut m, static_data) = tokio::join!(self.match_data(match_id, region), self.static_data());
        let m = m.as_mut().map_err(|e| e.clone())?;
        if let Some(parts) = m["info"]["participants"].as_array_mut() {
            for p in parts {
                if let Some(raw_name) = p["championName"].as_str().map(String::from) {
                    if let Some(display) = static_data.champion_names.get(&raw_name) {
                        p["championName"] = Value::String(display.clone());
                    }
                }
            }
        }
        Ok(m.clone())
    }
}

pub fn region_of_match(match_id: &str) -> Result<String, String> {
    let prefix = match_id
        .split('_')
        .next()
        .unwrap_or("")
        .to_lowercase();
    platform_region(&prefix)
        .map(String::from)
        .ok_or_else(|| format!("Cannot infer region from match id \"{match_id}\"."))
}

fn describe_status(status: u16, pathname: &str) -> String {
    match status {
        400 => format!("Riot API rejected the request (400) for {pathname}."),
        401 | 403 => format!(
            "Riot API refused the key ({status}). Development keys expire every 24 hours — regenerate one at https://developer.riotgames.com (or register a Personal API Key) and save it in Settings."
        ),
        404 => format!("Not found (404): {pathname}."),
        429 => "Riot API rate limit exceeded (429) even after retries. Wait a couple of minutes and refresh.".to_string(),
        _ => format!("Riot API error {status} for {pathname}."),
    }
}
