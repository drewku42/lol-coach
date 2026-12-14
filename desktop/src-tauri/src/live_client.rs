// Official Riot Live Client Data API (https://127.0.0.1:2999/liveclientdata/allgamedata)
// 100% ToS-compliant, local-only, zero Riot API calls, zero memory reading.
// Powers the single-monitor transparent HUD overlay + "Challenger Earpiece" nudges.
use crate::analysis::{clock, round_dec};
use crate::plan::Focus;
use crate::riot::StaticData;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveFocusTrack {
    pub title: String,
    pub metric: String,
    pub current: f64,
    pub threshold: f64,
    pub op: String,
    pub passing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EarpieceNudge {
    pub severity: String, // "info" | "warn" | "good"
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePlayerGold {
    pub champion: String,
    pub position: String,
    pub is_me: bool,
    pub item_gold: i64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub cs: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveHudSnapshot {
    pub active: bool,
    pub is_mock: bool,
    pub game_time_sec: f64,
    pub clock: String,
    pub game_mode: String,
    pub champion: String,
    pub role: String,
    pub level: i64,
    pub current_gold: i64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub cs: i64,
    pub cs_per_min: f64,
    pub projected_cs_10: Option<i64>,
    pub ward_score: f64,
    pub has_control_ward: bool,
    pub has_farsight: bool,
    pub has_yellow_trinket: bool,
    pub ally_item_gold: i64,
    pub enemy_item_gold: i64,
    pub team_gold_diff: i64,
    pub lane_gold_diff: Option<i64>,
    pub lane_opponent: Option<String>,
    pub focuses: Vec<LiveFocusTrack>,
    pub nudges: Vec<EarpieceNudge>,
    pub allies: Vec<LivePlayerGold>,
    pub enemies: Vec<LivePlayerGold>,
}

fn live_http_client() -> Result<Client, String> {
    // Riot's local Live Client Data API on 127.0.0.1:2999 uses a self-signed localhost certificate.
    Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_millis(1200))
        .build()
        .map_err(|e| e.to_string())
}

fn norm_pos(p: &str) -> &'static str {
    match p.trim().to_uppercase().as_str() {
        "TOP" => "top",
        "JUNGLE" => "jungle",
        "MIDDLE" | "MID" => "mid",
        "BOTTOM" | "BOT" | "ADC" => "adc",
        "UTILITY" | "SUPPORT" => "support",
        _ => "",
    }
}

pub async fn poll_live_game(
    static_data: &StaticData,
    active_focuses: &[Focus],
) -> Option<LiveHudSnapshot> {
    let client = live_http_client().ok()?;
    let resp = client
        .get("https://127.0.0.1:2999/liveclientdata/allgamedata")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let data: Value = resp.json().await.ok()?;
    parse_live_payload(&data, static_data, active_focuses)
}

pub fn parse_live_payload(
    data: &Value,
    static_data: &StaticData,
    active_focuses: &[Focus],
) -> Option<LiveHudSnapshot> {
    let game_time = data["gameData"]["gameTime"].as_f64().unwrap_or(0.0);
    let game_mode = data["gameData"]["gameMode"]
        .as_str()
        .unwrap_or("CLASSIC")
        .to_string();
    let active = &data["activePlayer"];
    let my_name = active["riotIdGameName"]
        .as_str()
        .or_else(|| active["summonerName"].as_str())
        .unwrap_or("");
    let my_riot_id = active["riotId"].as_str().unwrap_or("");
    let level = active["level"].as_i64().unwrap_or(1);
    let current_gold = active["currentGold"].as_f64().unwrap_or(0.0).round() as i64;

    let players = data["allPlayers"].as_array()?;
    let me_row = players.iter().find(|p| {
        let p_rid = p["riotId"].as_str().unwrap_or("");
        let p_name = p["riotIdGameName"]
            .as_str()
            .or_else(|| p["summonerName"].as_str())
            .unwrap_or("");
        (!my_riot_id.is_empty() && p_rid.eq_ignore_ascii_case(my_riot_id))
            || (!my_name.is_empty() && p_name.eq_ignore_ascii_case(my_name))
    })?;

    let my_team = me_row["team"].as_str().unwrap_or("ORDER");
    let my_champ = me_row["championName"]
        .as_str()
        .unwrap_or("Unknown")
        .to_string();
    let my_role = norm_pos(me_row["position"].as_str().unwrap_or("")).to_string();

    let item_value_of = |p: &Value| -> i64 {
        p["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|it| {
                        let id = it["itemID"].as_i64().unwrap_or(0).to_string();
                        let price = it["price"].as_i64().unwrap_or(0);
                        let count = it["count"].as_i64().unwrap_or(1).max(1);
                        let unit = static_data.item_gold.get(&id).copied().unwrap_or(price);
                        unit * count
                    })
                    .sum()
            })
            .unwrap_or(0)
    };

    let mut allies = Vec::new();
    let mut enemies = Vec::new();
    let mut ally_gold = 0i64;
    let mut enemy_gold = 0i64;
    let mut my_item_gold = 0i64;
    let mut lane_opp_gold: Option<i64> = None;
    let mut lane_opp_name: Option<String> = None;

    for p in players {
        let team = p["team"].as_str().unwrap_or("");
        let pos = norm_pos(p["position"].as_str().unwrap_or("")).to_string();
        let champ = p["championName"].as_str().unwrap_or("?").to_string();
        let ig = item_value_of(p);
        let sc = &p["scores"];
        let is_me = std::ptr::eq(p, me_row);
        if is_me {
            my_item_gold = ig;
        }
        let row = LivePlayerGold {
            champion: champ.clone(),
            position: pos.clone(),
            is_me,
            item_gold: ig,
            kills: sc["kills"].as_i64().unwrap_or(0),
            deaths: sc["deaths"].as_i64().unwrap_or(0),
            assists: sc["assists"].as_i64().unwrap_or(0),
            cs: sc["creepScore"].as_i64().unwrap_or(0),
        };
        if team == my_team {
            ally_gold += ig;
            allies.push(row);
        } else {
            enemy_gold += ig;
            if !my_role.is_empty() && pos == my_role {
                lane_opp_gold = Some(ig);
                lane_opp_name = Some(champ);
            }
            enemies.push(row);
        }
    }

    let scores = &me_row["scores"];
    let kills = scores["kills"].as_i64().unwrap_or(0);
    let deaths = scores["deaths"].as_i64().unwrap_or(0);
    let assists = scores["assists"].as_i64().unwrap_or(0);
    let cs = scores["creepScore"].as_i64().unwrap_or(0);
    let ward_score = round_dec(scores["wardScore"].as_f64().unwrap_or(0.0), 1);
    let mins = (game_time / 60.0).max(0.25);
    let cs_per_min = if game_time >= 100.0 {
        round_dec(cs as f64 / mins, 1)
    } else {
        0.0
    };
    let projected_cs_10 = if game_time >= 180.0 && game_time <= 600.0 {
        Some(((cs as f64 / (game_time - 90.0).max(60.0)) * 510.0).round() as i64)
    } else {
        None
    };

    let my_items = me_row["items"].as_array();
    let has_item = |id: i64| -> bool {
        my_items
            .map(|arr| arr.iter().any(|it| it["itemID"].as_i64() == Some(id)))
            .unwrap_or(false)
    };
    let has_control_ward = has_item(2055);
    let has_farsight = has_item(3363);
    let has_yellow_trinket = has_item(3340);

    let lane_gold_diff = lane_opp_gold.map(|og| (my_item_gold + current_gold) - og);
    let team_gold_diff = ally_gold - enemy_gold;

    // Live focus tracking
    let mut focuses = Vec::new();
    for f in active_focuses.iter().filter(|x| x.status == "active") {
        let cur = match f.metric.as_str() {
            "deaths" => Some(deaths as f64),
            "early_deaths" if game_time <= 840.0 => Some(deaths as f64),
            "mid_deaths" if game_time > 840.0 && game_time <= 1500.0 => Some(deaths as f64),
            "cs_per_min" => Some(cs_per_min),
            "cs_at_10" if game_time <= 660.0 => Some(cs as f64),
            "vision_per_min" => Some(round_dec(ward_score / mins, 2)),
            "control_wards" => Some(if has_control_ward { 1.0 } else { 0.0 }),
            _ => None,
        };
        if let Some(val) = cur {
            let passing = if f.op == ">=" {
                val >= f.threshold
            } else {
                val <= f.threshold
            };
            focuses.push(LiveFocusTrack {
                title: f.title.clone(),
                metric: f.metric.clone(),
                current: val,
                threshold: f.threshold,
                op: f.op.clone(),
                passing,
            });
        }
    }

    let nudges = build_earpiece_nudges(
        game_time,
        &my_role,
        level,
        current_gold,
        kills,
        deaths,
        cs_per_min,
        has_control_ward,
        has_farsight,
        has_yellow_trinket,
        lane_gold_diff,
    );

    Some(LiveHudSnapshot {
        active: true,
        is_mock: false,
        game_time_sec: game_time,
        clock: clock((game_time * 1000.0) as i64),
        game_mode,
        champion: my_champ,
        role: my_role,
        level,
        current_gold,
        kills,
        deaths,
        assists,
        cs,
        cs_per_min,
        projected_cs_10,
        ward_score,
        has_control_ward,
        has_farsight,
        has_yellow_trinket,
        ally_item_gold: ally_gold,
        enemy_item_gold: enemy_gold,
        team_gold_diff,
        lane_gold_diff,
        lane_opponent: lane_opp_name,
        focuses,
        nudges,
        allies,
        enemies,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_earpiece_nudges(
    game_time: f64,
    role: &str,
    level: i64,
    current_gold: i64,
    kills: i64,
    deaths: i64,
    cs_per_min: f64,
    has_control_ward: bool,
    has_farsight: bool,
    has_yellow_trinket: bool,
    lane_gold_diff: Option<i64>,
) -> Vec<EarpieceNudge> {
    let mut out = Vec::new();

    if (160.0..=215.0).contains(&game_time) {
        out.push(EarpieceNudge {
            severity: "warn".into(),
            title: "First jungle clear window".into(),
            body: "Enemy jungler finishes full clear around 3:15–3:30. Drop river/tri-bush ward before shoving.".into(),
        });
    }

    if game_time >= 480.0 && game_time <= 1500.0 && !has_control_ward && current_gold >= 75 {
        out.push(EarpieceNudge {
            severity: "info".into(),
            title: "Control ward reminder".into(),
            body: "Grab a 75g Control Ward on your next recall for river or objective setup.".into(),
        });
    }

    if role == "adc" && level >= 9 && game_time >= 840.0 && has_yellow_trinket && !has_farsight {
        out.push(EarpieceNudge {
            severity: "warn".into(),
            title: "Swap to Farsight (Blue)".into(),
            body: "Don't face-check dark river/jungle with Yellow Trinket — swap to Blue Trinket on next base.".into(),
        });
    }

    if (840.0..=1500.0).contains(&game_time) && (kills >= 4 || lane_gold_diff.unwrap_or(0) >= 1000) {
        out.push(EarpieceNudge {
            severity: "good".into(),
            title: "Protect your mid-game bounty".into(),
            body: if role == "adc" {
                "You're ahead on your 2-item spike. Hold mid wave, only catch side waves to river, play around objectives.".into()
            } else {
                "You hold the lead — force fights around objectives with vision instead of solo skirmishes.".into()
            },
        });
    }

    if game_time >= 1500.0 && deaths <= 3 && kills >= 5 {
        out.push(EarpieceNudge {
            severity: "info".into(),
            title: "Late-game death discipline".into(),
            body: "Death timers are 40s+. Stay grouped behind frontline and wait for key enemy CC before stepping up.".into(),
        });
    }

    if out.is_empty() && game_time >= 300.0 && cs_per_min >= 7.2 && role != "support" {
        out.push(EarpieceNudge {
            severity: "good".into(),
            title: "Strong farm pace".into(),
            body: format!("Running {cs_per_min:.1} CS/min — keep banking clean waves between skirmishes."),
        });
    }

    out.truncate(2);
    out
}

/// Sample HUD snapshot for testing & positioning the overlay on a single monitor before queuing.
pub fn mock_snapshot() -> LiveHudSnapshot {
    LiveHudSnapshot {
        active: true,
        is_mock: true,
        game_time_sec: 985.0,
        clock: "16:25".into(),
        game_mode: "CLASSIC".into(),
        champion: "Lucian".into(),
        role: "adc".into(),
        level: 10,
        current_gold: 1120,
        kills: 6,
        deaths: 1,
        assists: 4,
        cs: 128,
        cs_per_min: 7.8,
        projected_cs_10: None,
        ward_score: 14.0,
        has_control_ward: false,
        has_farsight: false,
        has_yellow_trinket: true,
        ally_item_gold: 27850,
        enemy_item_gold: 25400,
        team_gold_diff: 2450,
        lane_gold_diff: Some(1650),
        lane_opponent: Some("Vayne".into()),
        focuses: vec![
            LiveFocusTrack {
                title: "Mid-game deaths".into(),
                metric: "mid_deaths".into(),
                current: 0.0,
                threshold: 1.0,
                op: "<=".into(),
                passing: true,
            },
            LiveFocusTrack {
                title: "Control ward".into(),
                metric: "control_wards".into(),
                current: 0.0,
                threshold: 1.0,
                op: ">=".into(),
                passing: false,
            },
        ],
        nudges: vec![
            EarpieceNudge {
                severity: "warn".into(),
                title: "Swap to Farsight (Blue)".into(),
                body: "Don't face-check dark river/jungle with Yellow Trinket — swap to Blue Trinket on next base.".into(),
            },
            EarpieceNudge {
                severity: "good".into(),
                title: "Protect your mid-game bounty".into(),
                body: "You're +1,650g ahead on your 2-item spike. Hold mid wave and play around objectives.".into(),
            },
        ],
        allies: vec![
            LivePlayerGold { champion: "Lucian".into(), position: "adc".into(), is_me: true, item_gold: 6400, kills: 6, deaths: 1, assists: 4, cs: 128 },
        ],
        enemies: vec![
            LivePlayerGold { champion: "Vayne".into(), position: "adc".into(), is_me: false, item_gold: 4750, kills: 1, deaths: 4, assists: 2, cs: 102 },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_live_client_payload_and_generates_earpiece_nudges() {
        let mut s = StaticData::default();
        s.item_gold.insert("3508".into(), 3150);
        s.item_gold.insert("3006".into(), 1100);
        let payload = json!({
            "gameData": { "gameTime": 920.0, "gameMode": "CLASSIC" },
            "activePlayer": { "riotId": "Baja#42069", "level": 10, "currentGold": 850.0 },
            "allPlayers": [
                {
                    "riotId": "Baja#42069",
                    "championName": "Lucian",
                    "team": "ORDER",
                    "position": "BOTTOM",
                    "scores": { "kills": 5, "deaths": 1, "assists": 3, "creepScore": 120, "wardScore": 12.0 },
                    "items": [
                        { "itemID": 3508, "price": 3150, "count": 1 },
                        { "itemID": 3006, "price": 1100, "count": 1 },
                        { "itemID": 3340, "price": 0, "count": 1 }
                    ]
                },
                {
                    "riotId": "Enemy#NA1",
                    "championName": "Vayne",
                    "team": "CHAOS",
                    "position": "BOTTOM",
                    "scores": { "kills": 1, "deaths": 4, "assists": 1, "creepScore": 95, "wardScore": 6.0 },
                    "items": [{ "itemID": 3006, "price": 1100, "count": 1 }]
                }
            ]
        });
        let snap = parse_live_payload(&payload, &s, &[]).unwrap();
        assert_eq!(snap.champion, "Lucian");
        assert_eq!(snap.ally_item_gold, 4250);
        assert_eq!(snap.enemy_item_gold, 1100);
        assert_eq!(snap.team_gold_diff, 3150);
        assert!(snap.has_yellow_trinket);
        assert!(!snap.has_farsight);
        assert!(snap.nudges.iter().any(|n| n.title.contains("Farsight")));
    }
}
