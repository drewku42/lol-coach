use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const DEFAULT_ENDPOINT: &str = "https://mcp-api.op.gg/mcp";
const CLIENT_NAME: &str = "lol-coach/0.4";

pub fn opgg_champion(name: &str) -> String {
    let stripped: String = name.chars().filter(|&c| c != '\'' && c != '.').collect();
    let mut out = String::new();
    let mut prev_us = true;
    for c in stripped.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_uppercase());
            prev_us = false;
        } else if !prev_us {
            out.push('_');
            prev_us = true;
        }
    }
    out.trim_matches('_').to_string()
}

#[derive(Clone)]
pub struct OpggClient {
    http: Client,
    endpoint: String,
    session: Arc<Mutex<Option<String>>>,
    next_id: Arc<Mutex<u64>>,
    cache: Arc<Mutex<HashMap<String, (Instant, Value)>>>,
}

impl Default for OpggClient {
    fn default() -> Self {
        Self::new()
    }
}

impl OpggClient {
    pub fn new() -> Self {
        let endpoint = std::env::var("LOL_COACH_OPGG_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_ENDPOINT.to_string());
        let http = Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent("lol-coach-desktop/0.4.0")
            .build()
            .expect("failed to build OP.GG HTTP client");
        Self {
            http,
            endpoint,
            session: Arc::new(Mutex::new(None)),
            next_id: Arc::new(Mutex::new(1)),
            cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    async fn rpc(&self, method: &str, params: Option<Value>, notify: bool) -> Result<Value, String> {
        let mut req = self
            .http
            .post(&self.endpoint)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        if let Some(ref sid) = *self.session.lock().await {
            req = req.header("Mcp-Session-Id", sid);
        }
        let mut body = json!({ "jsonrpc": "2.0", "method": method });
        if let Some(p) = params {
            body["params"] = p;
        }
        if !notify {
            let mut id = self.next_id.lock().await;
            body["id"] = json!(*id);
            *id += 1;
        }

        let res = req
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("OP.GG network error: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("OP.GG returned HTTP {}", res.status().as_u16()));
        }
        if let Some(sid) = res
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
        {
            *self.session.lock().await = Some(sid.to_string());
        }
        if notify {
            return Ok(Value::Null);
        }
        let text = res.text().await.map_err(|e| e.to_string())?;
        let sse_lines: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("data:").map(str::trim))
            .collect();
        let payload = sse_lines.last().copied().unwrap_or(text.as_str());
        let msg: Value = serde_json::from_str(payload).map_err(|e| format!("OP.GG JSON error: {e}"))?;
        if let Some(err) = msg.get("error") {
            let m = err["message"].as_str().unwrap_or("unknown OP.GG error");
            return Err(format!("OP.GG error: {m}"));
        }
        Ok(msg["result"].clone())
    }

    pub async fn call_tool(&self, name: &str, mut args: Value) -> Result<String, String> {
        if self.session.lock().await.is_none() {
            self.rpc(
                "initialize",
                Some(json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": "lol-coach", "version": "0.4" }
                })),
                false,
            )
            .await?;
            let _ = self.rpc("notifications/initialized", None, true).await;
        }
        if let Some(obj) = args.as_object_mut() {
            obj.insert("client_app".to_string(), json!(CLIENT_NAME));
        }
        let result = match self
            .rpc("tools/call", Some(json!({ "name": name, "arguments": args })), false)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                *self.session.lock().await = None;
                return Err(e);
            }
        };
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_string();
        if result["isError"].as_bool().unwrap_or(false) {
            return Err(format!("OP.GG: {}", &text[..text.len().min(200)]));
        }
        Ok(text)
    }

    pub async fn matchup(
        &self,
        champion: &str,
        opponent: &str,
        position: &str,
    ) -> Result<Value, String> {
        let key = format!("{champion}|{opponent}|{position}");
        {
            let cache = self.cache.lock().await;
            if let Some((at, val)) = cache.get(&key) {
                if at.elapsed() < Duration::from_secs(6 * 3600) {
                    return Ok(val.clone());
                }
            }
        }
        let raw_text = self
            .call_tool(
                "lol_get_lane_matchup_guide",
                json!({
                    "position": position,
                    "my_champion": opgg_champion(champion),
                    "opponent_champion": opgg_champion(opponent),
                }),
            )
            .await?;
        let raw: Value =
            serde_json::from_str(&raw_text).map_err(|e| format!("Invalid OP.GG payload: {e}"))?;
        let summary = summarize_matchup(&raw, opponent);
        self.cache
            .lock()
            .await
            .insert(key, (Instant::now(), summary.clone()));
        Ok(summary)
    }
}

fn rate(x: &Value) -> Value {
    let play = x["play"].as_f64().unwrap_or(0.0);
    let win = x["win"].as_f64().unwrap_or(0.0);
    if play > 0.0 {
        json!((1000.0 * win / play).round() / 10.0)
    } else {
        Value::Null
    }
}

fn top_list<'a>(v: &'a Value, n: usize) -> Vec<&'a Value> {
    match v {
        Value::Array(arr) => arr.iter().take(n).collect(),
        Value::Null => vec![],
        other => vec![other],
    }
}

pub fn summarize_matchup(raw: &Value, opponent_name: &str) -> Value {
    let d = raw.get("data").unwrap_or(&Value::Null);
    let versus = d["counters"]
        .as_array()
        .and_then(|arr| arr.iter().find(|c| c["champion_name"].as_str() == Some(opponent_name)));

    let map_build = |x: &Value| {
        json!({
            "items": x["ids_names"],
            "games": x["play"],
            "winRate": rate(x),
            "pickRate": (x["pick_rate"].as_f64().unwrap_or(0.0) * 100.0).round() as i64,
        })
    };

    let page = top_list(&d["rune_pages"], 1)
        .first()
        .and_then(|p| p["builds"].as_array()?.first())
        .or_else(|| top_list(&d["runes"], 1).first().copied());

    let runes = page.map(|p| {
        let primary_names = p["primary_rune_names"].as_array();
        let keystone = primary_names
            .and_then(|a| a.first())
            .cloned()
            .unwrap_or(Value::Null);
        let primary: Vec<Value> = primary_names
            .map(|a| a.iter().skip(1).cloned().collect())
            .unwrap_or_default();
        json!({
            "keystone": keystone,
            "primaryTree": p["primary_page_name"],
            "primaryTreeId": p["primary_page_id"],
            "primary": primary,
            "primaryIds": p["primary_rune_ids"],
            "secondaryTree": p["secondary_page_name"],
            "secondaryTreeId": p["secondary_page_id"],
            "secondary": p["secondary_rune_names"],
            "secondaryIds": p["secondary_rune_ids"],
            "statModIds": p["stat_mod_ids"],
            "games": p["play"],
            "winRate": rate(p),
        })
    });

    let core_builds: Vec<Value> = top_list(&d["core_items"], 3)
        .into_iter()
        .map(map_build)
        .collect();
    let boots = top_list(&d["boots"], 1).first().map(|b| map_build(b));
    let starter = top_list(&d["starter_items"], 1).first().map(|b| map_build(b));
    let spells_entry = top_list(&d["summoner_spells"], 1).first().copied();
    let spells = spells_entry
        .map(|s| s["ids_names"].clone())
        .unwrap_or(Value::Null);
    let spell_ids = spells_entry
        .map(|s| s["ids"].clone())
        .unwrap_or(Value::Null);
    let skill_order = top_list(&d["skills"], 1)
        .first()
        .and_then(|s| s["order"].as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    let game_lengths: Vec<Value> = d["game_lengths"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|g| {
                    json!({
                        "fromMinute": g["game_length"],
                        "winRate": (g["rate"].as_f64().unwrap_or(0.0) * 1000.0).round() / 10.0,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    json!({
        "champion": raw["my_champion"],
        "opponent": raw["opponent_champion"],
        "position": raw["position"],
        "headToHead": versus.map(|v| json!({ "games": v["play"], "winRate": rate(v) })),
        "laneAdvantage": d.get("lane_advantage_champion").cloned().unwrap_or(Value::Null),
        "soloKillAdvantage": d.get("lane_solo_kill_advantage_champion").cloned().unwrap_or(Value::Null),
        "playStyle": d.get("recommended_play_style").cloned().unwrap_or(Value::Null),
        "tip": d.get("opponent_champion_tip").cloned().unwrap_or(Value::Null),
        "coreBuilds": core_builds,
        "boots": boots,
        "starter": starter,
        "runes": runes,
        "summonerSpells": spells,
        "summonerSpellIds": spell_ids,
        "skillOrder": skill_order,
        "winRateByGameLength": game_lengths,
        "source": "OP.GG",
    })
}

impl OpggClient {
    /// Fetch standard champion build/runes/spells for a role when no enemy lane opponent is locked yet.
    pub async fn champion_build(
        &self,
        champion: &str,
        position: &str,
        tier: &str,
    ) -> Result<Value, String> {
        let key = format!("champ|{champion}|{position}|{tier}");
        {
            let cache = self.cache.lock().await;
            if let Some((at, val)) = cache.get(&key) {
                if at.elapsed() < Duration::from_secs(6 * 3600) {
                    return Ok(val.clone());
                }
            }
        }
        let raw_text = self
            .call_tool(
                "lol_get_champion_analysis",
                json!({
                    "game_mode": "RANKED",
                    "champion": opgg_champion(champion),
                    "position": position,
                    "tier": tier,
                    "desired_output_fields": [
                        "data.summary",
                        "data.core_items",
                        "data.boots",
                        "data.runes",
                        "data.skills",
                        "data.summoner_spells"
                    ],
                }),
            )
            .await?;

        // OP.GG champion_analysis may return JSON or a structured summary text; parse JSON if available.
        let summary = if let Ok(raw) = serde_json::from_str::<Value>(&raw_text) {
            summarize_matchup(&raw, "")
        } else {
            parse_opgg_repr(&raw_text, champion, position)
        };
        self.cache
            .lock()
            .await
            .insert(key, (Instant::now(), summary.clone()));
        Ok(summary)
    }
}

/// Best-effort parser for OP.GG's compact constructor text format (e.g. `Runes(8005,8000,"Precision",[...])`).
fn parse_opgg_repr(text: &str, champion: &str, position: &str) -> Value {
    let mut core_items: Vec<String> = Vec::new();
    let mut skill_order = String::new();
    let mut primary_tree_id: Option<i64> = None;
    let mut secondary_tree_id: Option<i64> = None;
    let mut primary_ids: Vec<i64> = Vec::new();
    let mut secondary_ids: Vec<i64> = Vec::new();
    let mut stat_mod_ids: Vec<i64> = Vec::new();
    let mut primary_names: Vec<String> = Vec::new();
    let mut secondary_names: Vec<String> = Vec::new();
    let mut spell_ids: Vec<i64> = Vec::new();

    if let Some(pos) = text.find("CoreItems(") {
        let slice = &text[pos..];
        if let Some(q1) = slice.find("[\"") {
            if let Some(q2) = slice[q1..].find(']') {
                let arr = &slice[q1..=q1 + q2];
                if let Ok(v) = serde_json::from_str::<Vec<String>>(arr) {
                    core_items = v;
                }
            }
        }
        // Look for 2-element numeric spell ID array (e.g. CoreItems([4,21],[4,21],...))
        for seg in text.split("CoreItems(").skip(1) {
            if let Some(end) = seg.find(']') {
                if let Ok(nums) = serde_json::from_str::<Vec<i64>>(&seg[..=end]) {
                    if nums.len() == 2 && nums.iter().all(|&n| n > 0 && n < 60) {
                        spell_ids = nums;
                        break;
                    }
                }
            }
        }
    }

    if let Some(pos) = text.find("Runes(") {
        let slice = &text[pos + 6..];
        // Format: Runes(keystoneId, primaryPageId, "PrimaryName", [primaryIds], [primaryNames], secondaryPageId, "SecName", [secIds], [secNames], [statIds], ...)
        let mut cursor = 0usize;
        let parts: Vec<&str> = slice.split(',').collect();
        if parts.len() >= 2 {
            primary_tree_id = parts[1].trim().parse::<i64>().ok();
        }
        // Extract JSON arrays in order inside Runes(...)
        let mut arrays: Vec<String> = Vec::new();
        while let Some(a_start) = slice[cursor..].find('[') {
            let abs_start = cursor + a_start;
            if let Some(a_end) = slice[abs_start..].find(']') {
                arrays.push(slice[abs_start..=abs_start + a_end].to_string());
                cursor = abs_start + a_end + 1;
                if arrays.len() >= 6 {
                    break;
                }
            } else {
                break;
            }
        }
        if arrays.len() >= 5 {
            primary_ids = serde_json::from_str(&arrays[0]).unwrap_or_default();
            primary_names = serde_json::from_str(&arrays[1]).unwrap_or_default();
            secondary_ids = serde_json::from_str(&arrays[2]).unwrap_or_default();
            secondary_names = serde_json::from_str(&arrays[3]).unwrap_or_default();
            stat_mod_ids = serde_json::from_str(&arrays[4]).unwrap_or_default();
        }
        // Extract secondaryTreeId right after primaryNames array
        if let Some(p_end) = slice.find(&arrays.get(1).cloned().unwrap_or_default()) {
            let after = &slice[p_end + arrays[1].len()..];
            if let Some(num_tok) = after.trim_start_matches(',').split(',').next() {
                secondary_tree_id = num_tok.trim().parse::<i64>().ok();
            }
        }
    }

    if let Some(pos) = text.find("Skills([") {
        let slice = &text[pos + 7..];
        if let Some(end) = slice.find(']') {
            if let Ok(letters) = serde_json::from_str::<Vec<String>>(&slice[..=end]) {
                skill_order = letters.join("");
            }
        }
    }

    let keystone = primary_names.first().cloned().unwrap_or_default();
    let primary_rest: Vec<String> = primary_names.into_iter().skip(1).collect();

    json!({
        "champion": champion,
        "opponent": Value::Null,
        "position": position,
        "coreBuilds": if core_items.is_empty() { json!([]) } else { json!([{ "items": core_items, "games": null, "winRate": null, "pickRate": null }]) },
        "runes": if primary_ids.is_empty() { Value::Null } else { json!({
            "keystone": keystone,
            "primaryTreeId": primary_tree_id,
            "primary": primary_rest,
            "primaryIds": primary_ids,
            "secondaryTreeId": secondary_tree_id,
            "secondary": secondary_names,
            "secondaryIds": secondary_ids,
            "statModIds": stat_mod_ids,
        })},
        "summonerSpellIds": if spell_ids.is_empty() { Value::Null } else { json!(spell_ids) },
        "skillOrder": skill_order,
        "source": "OP.GG",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_opgg_champion_names() {
        assert_eq!(opgg_champion("Miss Fortune"), "MISS_FORTUNE");
        assert_eq!(opgg_champion("Kai'Sa"), "KAISA");
        assert_eq!(opgg_champion("Dr. Mundo"), "DR_MUNDO");
        assert_eq!(opgg_champion("Nunu & Willump"), "NUNU_WILLUMP");
    }
}
