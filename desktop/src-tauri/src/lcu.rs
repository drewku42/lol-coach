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
