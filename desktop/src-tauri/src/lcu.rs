// Local League Client (LCU) lockfile discovery & live status reader.
// Reads League's local lockfile on Windows and macOS to detect game phases
// (Lobby -> ChampSelect -> InProgress -> EndOfGame) and current Riot ID
// without spending any Riot API quota.
use crate::config::{load_config, normalize_platform};
use base64::Engine;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
#[cfg(target_os = "windows")]
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct LockfileInfo {
    pub path: PathBuf,
    pub port: u16,
    pub password: String,
    pub protocol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LcuStatus {
    pub connected: bool,
    pub phase: String,
    pub phase_label: String,
    pub in_game: bool,
    pub summoner_riot_id: Option<String>,
    pub detected_platform: Option<String>,
    pub lockfile_path: Option<String>,
}

impl Default for LcuStatus {
    fn default() -> Self {
        Self {
            connected: false,
            phase: "Disconnected".to_string(),
            phase_label: "League Client not detected".to_string(),
            in_game: false,
            summoner_riot_id: None,
            detected_platform: None,
            lockfile_path: None,
        }
    }
}

pub fn parse_lockfile(content: &str, path: PathBuf) -> Option<LockfileInfo> {
    let parts: Vec<&str> = content.trim().split(':').collect();
    if parts.len() < 5 {
        return None;
    }
    let port = parts[2].parse::<u16>().ok()?;
    let password = parts[3].to_string();
    let protocol = parts[4].to_string();
    if password.is_empty() {
        return None;
    }
    Some(LockfileInfo {
        path,
        port,
        password,
        protocol,
    })
}

fn candidate_lockfile_paths(custom: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let c = custom.trim();
    if !c.is_empty() {
        let p = PathBuf::from(c);
        if p.file_name().and_then(|n| n.to_str()) == Some("lockfile") {
            paths.push(p);
        } else {
            paths.push(p.join("lockfile"));
        }
    }

    #[cfg(target_os = "windows")]
    {
        for drive in ["C:", "D:", "E:"] {
            paths.push(PathBuf::from(format!(
                "{drive}\\Riot Games\\League of Legends\\lockfile"
            )));
        }
        if let Ok(pf) = std::env::var("PROGRAMFILES") {
            paths.push(Path::new(&pf).join("Riot Games\\League of Legends\\lockfile"));
        }
    }

    #[cfg(target_os = "macos")]
    {
        paths.push(PathBuf::from(
            "/Applications/League of Legends.app/Contents/LoL/lockfile",
        ));
        if let Some(home) = dirs::home_dir() {
            paths.push(
                home.join("Applications/League of Legends.app/Contents/LoL/lockfile"),
            );
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            paths.push(home.join(".config/lol-coach/lockfile"));
        }
    }

    paths
}

pub fn find_lockfile() -> Option<LockfileInfo> {
    let cfg = load_config();
    for path in candidate_lockfile_paths(&cfg.lcu_path) {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Some(info) = parse_lockfile(&content, path) {
                return Some(info);
            }
        }
    }
    None
}

fn lcu_http_client() -> Result<Client, String> {
    // League Client uses a local self-signed certificate on 127.0.0.1 only.
    Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())
}

async fn lcu_get(info: &LockfileInfo, endpoint: &str) -> Result<Value, String> {
    let client = lcu_http_client()?;
    let auth = base64::engine::general_purpose::STANDARD
        .encode(format!("riot:{}", info.password));
    let url = format!("{}://127.0.0.1:{}{}", info.protocol, info.port, endpoint);
    let resp = client
        .get(url)
        .header("Authorization", format!("Basic {auth}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("LCU HTTP {}", resp.status().as_u16()));
    }
    resp.json::<Value>().await.map_err(|e| e.to_string())
}

pub fn friendly_phase(phase: &str) -> &'static str {
    match phase {
        "None" => "Client Idle",
        "Lobby" => "In Lobby",
        "Matchmaking" => "In Queue",
        "ReadyCheck" => "Match Found",
        "ChampSelect" => "Champion Select",
        "GameStart" => "Loading Game",
        "InProgress" => "In Game",
        "Reconnect" => "Reconnecting",
        "WaitingForStats" => "Finishing Match",
        "PreEndOfGame" | "EndOfGame" => "Post-Game Screen",
        _ => "League Connected",
    }
}

pub async fn poll_status() -> LcuStatus {
    let Some(info) = find_lockfile() else {
        return LcuStatus::default();
    };

    let phase = match lcu_get(&info, "/lol-gameflow/v1/gameflow-phase").await {
        Ok(Value::String(s)) => s,
        Ok(_) => "None".to_string(),
        Err(_) => return LcuStatus::default(),
    };

    let summoner = lcu_get(&info, "/lol-summoner/v1/current-summoner")
        .await
        .ok();
    let summoner_riot_id = summoner.as_ref().and_then(|s| {
        let name = s["gameName"].as_str()?;
        let tag = s["tagLine"].as_str()?;
        if name.is_empty() || tag.is_empty() {
            None
        } else {
            Some(format!("{name}#{tag}"))
        }
    });

    let region_info = lcu_get(&info, "/riotclient/region-locale").await.ok();
    let detected_platform = region_info
        .as_ref()
        .and_then(|r| r["region"].as_str())
        .and_then(|raw| normalize_platform(raw).ok().flatten());

    let in_game = matches!(phase.as_str(), "InProgress" | "GameStart" | "Reconnect");
    LcuStatus {
        connected: true,
        phase_label: friendly_phase(&phase).to_string(),
        phase,
        in_game,
        summoner_riot_id,
        detected_platform,
        lockfile_path: Some(info.path.to_string_lossy().to_string()),
    }
}

async fn lcu_request(
    info: &LockfileInfo,
    method: reqwest::Method,
    endpoint: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let client = lcu_http_client()?;
    let auth = base64::engine::general_purpose::STANDARD
        .encode(format!("riot:{}", info.password));
    let url = format!("{}://127.0.0.1:{}{}", info.protocol, info.port, endpoint);
    let mut req = client
        .request(method, url)
        .header("Authorization", format!("Basic {auth}"));
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req.send().await.map_err(|e| format!("LCU request failed: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let err_text = resp.text().await.unwrap_or_default();
        return Err(format!(
            "LCU returned HTTP {}: {}",
            status.as_u16(),
            &err_text[..err_text.len().min(180)]
        ));
    }
    let text = resp.text().await.unwrap_or_default();
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampSelectSlot {
    pub cell_id: i64,
    pub champion_id: i64,
    pub champion_intent_id: i64,
    pub assigned_position: String,
    pub spell1_id: i64,
    pub spell2_id: i64,
    pub is_local: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampSelectSession {
    pub active: bool,
    pub local_cell_id: i64,
    pub my_role: String,
    pub my_champion_id: i64,
    pub my_team: Vec<ChampSelectSlot>,
    pub their_team: Vec<ChampSelectSlot>,
    pub bans: Vec<i64>,
    pub my_team_bans: Vec<i64>,
    pub their_team_bans: Vec<i64>,
}

fn norm_lcu_position(pos: &str) -> String {
    match pos.trim().to_lowercase().as_str() {
        "top" => "top",
        "jungle" => "jungle",
        "middle" | "mid" => "mid",
        "bottom" | "bot" | "adc" => "adc",
        "utility" | "support" => "support",
        _ => "",
    }
    .to_string()
}

pub async fn get_champ_select_session() -> Result<Option<ChampSelectSession>, String> {
    let Some(info) = find_lockfile() else {
        return Ok(None);
    };
    let raw = match lcu_get(&info, "/lol-champ-select/v1/session").await {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };

    let local_cell = raw["localPlayerCellId"].as_i64().unwrap_or(-1);
    let parse_team = |arr: Option<&Vec<Value>>| -> Vec<ChampSelectSlot> {
        arr.map(|list| {
            list.iter()
                .map(|m| {
                    let cid = m["cellId"].as_i64().unwrap_or(-1);
                    ChampSelectSlot {
                        cell_id: cid,
                        champion_id: m["championId"].as_i64().unwrap_or(0),
                        champion_intent_id: m["championPickIntent"].as_i64().unwrap_or(0),
                        assigned_position: norm_lcu_position(
                            m["assignedPosition"].as_str().unwrap_or(""),
                        ),
                        spell1_id: m["spell1Id"].as_i64().unwrap_or(0),
                        spell2_id: m["spell2Id"].as_i64().unwrap_or(0),
                        is_local: cid == local_cell,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
    };

    let my_team = parse_team(raw["myTeam"].as_array());
    let their_team = parse_team(raw["theirTeam"].as_array());
    let me = my_team.iter().find(|s| s.is_local);
    let my_role = me
        .map(|s| s.assigned_position.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "adc".to_string());
    let my_champion_id = me
        .map(|s| if s.champion_id > 0 { s.champion_id } else { s.champion_intent_id })
        .unwrap_or(0);

    let parse_bans = |key: &str| -> Vec<i64> {
        raw["bans"][key]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|b| b.as_i64().filter(|&x| x > 0))
                    .collect()
            })
            .unwrap_or_default()
    };
    let my_team_bans = parse_bans("myTeamBans");
    let their_team_bans = parse_bans("theirTeamBans");
    let mut bans = my_team_bans.clone();
    bans.extend_from_slice(&their_team_bans);

    Ok(Some(ChampSelectSession {
        active: true,
        local_cell_id: local_cell,
        my_role,
        my_champion_id,
        my_team,
        their_team,
        bans,
        my_team_bans,
        their_team_bans,
    }))
}

/// 1-click import a rune page into the local League Client.
/// Replaces any existing `lol-coach:` page (or the first editable page if slots are full).
pub async fn import_runes(
    page_name: &str,
    primary_style_id: i64,
    sub_style_id: i64,
    selected_perk_ids: &[i64],
) -> Result<String, String> {
    let info = find_lockfile()
        .ok_or_else(|| "League Client is not running — launch League to import runes.".to_string())?;
    if selected_perk_ids.len() < 6 {
        return Err("Rune page is incomplete (need at least 6 rune IDs).".to_string());
    }

    let pages = lcu_get(&info, "/lol-perks/v1/pages").await?;
    let mut delete_id: Option<i64> = None;
    let mut editable_ids: Vec<i64> = Vec::new();
    if let Some(arr) = pages.as_array() {
        for p in arr {
            let editable = p["isEditable"].as_bool().unwrap_or(false)
                && p["isDeletable"].as_bool().unwrap_or(true);
            let id = p["id"].as_i64().unwrap_or(0);
            let name = p["name"].as_str().unwrap_or("");
            if editable && id > 0 {
                editable_ids.push(id);
                if name.starts_with("Tact:") || name.starts_with("lol-coach:") {
                    delete_id = Some(id);
                }
            }
        }
    }

    if let Some(id) = delete_id.or_else(|| editable_ids.first().copied()) {
        let _ = lcu_request(
            &info,
            reqwest::Method::DELETE,
            &format!("/lol-perks/v1/pages/{id}"),
            None,
        )
        .await;
    }

    let payload = serde_json::json!({
        "name": page_name,
        "primaryStyleId": primary_style_id,
        "subStyleId": sub_style_id,
        "selectedPerkIds": selected_perk_ids,
        "current": true,
    });
    lcu_request(&info, reqwest::Method::POST, "/lol-perks/v1/pages", Some(payload)).await?;
    Ok(format!("Imported rune page \"{page_name}\" into League Client."))
}

/// 1-click import Summoner Spells during Champ Select (respects user's Flash-on-D/F setting).
pub async fn import_summoner_spells(spell1_id: i64, spell2_id: i64) -> Result<String, String> {
    let info = find_lockfile()
        .ok_or_else(|| "League Client is not running — enter Champ Select to import spells.".to_string())?;
    let payload = serde_json::json!({
        "spell1Id": spell1_id,
        "spell2Id": spell2_id,
    });
    lcu_request(
        &info,
        reqwest::Method::PATCH,
        "/lol-champ-select/v1/session/my-selection",
        Some(payload),
    )
    .await?;
    Ok("Updated your Summoner Spells in Champ Select.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_lockfile() {
        let info = parse_lockfile(
            "LeagueClient:12345:54321:secret-pass:https",
            PathBuf::from("/tmp/lockfile"),
        )
        .unwrap();
        assert_eq!(info.port, 54321);
        assert_eq!(info.password, "secret-pass");
        assert_eq!(info.protocol, "https");
    }

    #[test]
    fn rejects_malformed_lockfile() {
        assert!(parse_lockfile("bad:data", PathBuf::from("/tmp/lockfile")).is_none());
    }
}
