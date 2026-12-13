// Pure analysis over Riot match-v5 payloads, including ward cadence & drought analysis.
use crate::riot::StaticData;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

pub fn queue_id(input: Option<&str>) -> Result<Option<u64>, String> {
    let raw = match input {
        Some(s) if !s.trim().is_empty() && s.trim().to_lowercase() != "all" => s.trim(),
        _ => return Ok(None),
    };
    if let Ok(n) = raw.parse::<u64>() {
        return Ok(Some(n));
    }
    match raw.to_lowercase().as_str() {
        "ranked_solo" => Ok(Some(420)),
        "ranked_flex" => Ok(Some(440)),
        "normal_draft" => Ok(Some(400)),
        "quickplay" => Ok(Some(490)),
        "swiftplay" => Ok(Some(480)),
        "aram" => Ok(Some(450)),
        "clash" => Ok(Some(700)),
        _ => Err(format!(
            "Unknown queue \"{raw}\". Use all, ranked_solo, ranked_flex, normal_draft, quickplay, swiftplay, aram, clash, or a numeric queue id."
        )),
    }
}

pub fn queue_name(id: i64) -> String {
    match id {
        420 => "ranked_solo".to_string(),
        440 => "ranked_flex".to_string(),
        400 => "normal_draft".to_string(),
        490 => "quickplay".to_string(),
        480 => "swiftplay".to_string(),
        450 => "aram".to_string(),
        700 => "clash".to_string(),
        other => format!("queue_{other}"),
    }
}

pub fn round_dec(n: f64, d: i32) -> f64 {
    if !n.is_finite() {
        return 0.0;
    }
    let factor = 10f64.powi(d);
    (n * factor).round() / factor
}

pub fn clock(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn role_of(p: &Value) -> Option<String> {
    let map = |s: &str| match s {
        "TOP" => Some("top"),
        "JUNGLE" => Some("jungle"),
        "MIDDLE" => Some("mid"),
        "BOTTOM" => Some("adc"),
        "UTILITY" => Some("support"),
        _ => None,
    };
    p["teamPosition"]
        .as_str()
        .and_then(map)
        .or_else(|| p["individualPosition"].as_str().and_then(map))
        .map(String::from)
}

pub fn find_player<'a>(m: &'a Value, puuid: &str) -> Result<&'a Value, String> {
    m["info"]["participants"]
        .as_array()
        .and_then(|arr| arr.iter().find(|x| x["puuid"].as_str() == Some(puuid)))
        .ok_or_else(|| {
            format!(
                "Player is not a participant in match {}.",
                m["metadata"]["matchId"].as_str().unwrap_or("?")
            )
        })
}

pub fn lane_opponent<'a>(m: &'a Value, player: &Value) -> Option<&'a Value> {
    let pos = player["teamPosition"].as_str().filter(|s| !s.is_empty())?;
    let team_id = player["teamId"].as_i64()?;
    m["info"]["participants"].as_array()?.iter().find(|x| {
        x["teamId"].as_i64() != Some(team_id) && x["teamPosition"].as_str() == Some(pos)
    })
}

pub fn is_remake(m: &Value, p: &Value) -> bool {
    p["gameEndedInEarlySurrender"].as_bool().unwrap_or(false)
        || m["info"]["gameDuration"].as_i64().unwrap_or(0) < 300
}

fn cs_of(p: &Value) -> i64 {
    p["totalMinionsKilled"].as_i64().unwrap_or(0) + p["neutralMinionsKilled"].as_i64().unwrap_or(0)
}

fn kda_ratio_of(p: &Value) -> f64 {
    let k = p["kills"].as_f64().unwrap_or(0.0);
    let d = p["deaths"].as_f64().unwrap_or(0.0).max(1.0);
    let a = p["assists"].as_f64().unwrap_or(0.0);
    round_dec((k + a) / d, 2)
}

fn item_names(p: &Value, static_data: &StaticData) -> Vec<String> {
    let mut names = Vec::new();
    for i in 0..=6 {
        let key = format!("item{i}");
        let id = p[&key].as_i64().unwrap_or(0);
        if id > 0 {
            let id_s = id.to_string();
            let name = static_data
                .items
                .get(&id_s)
                .cloned()
                .unwrap_or_else(|| format!("item {id}"));
            names.push(name);
        }
    }
    names
}

fn runes_of(p: &Value, static_data: &StaticData) -> Value {
    let styles = match p["perks"]["styles"].as_array() {
        Some(a) if !a.is_empty() => a,
        _ => return Value::Null,
    };
    let name = |id: i64| {
        static_data
            .runes
            .get(&id.to_string())
            .cloned()
            .unwrap_or_else(|| format!("rune {id}"))
    };
    let primary = styles
        .iter()
        .find(|x| x["description"].as_str() == Some("primaryStyle"))
        .or_else(|| styles.first());
    let secondary = styles
        .iter()
        .find(|x| x["description"].as_str() == Some("subStyle"))
        .or_else(|| styles.get(1));
    let Some(primary) = primary else {
        return Value::Null;
    };
    let picks = |style: &Value| -> Vec<String> {
        style["selections"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|sel| sel["perk"].as_i64().map(name))
                    .collect()
            })
            .unwrap_or_default()
    };
    let p_picks = picks(primary);
    let keystone = p_picks.first().cloned().unwrap_or_default();
    let p_rest: Vec<String> = p_picks.into_iter().skip(1).collect();
    let s_picks = secondary.map(picks).unwrap_or_default();
    json!({
        "keystone": keystone,
        "primaryTree": primary["style"].as_i64().map(name),
        "primary": p_rest,
        "secondaryTree": secondary.and_then(|s| s["style"].as_i64()).map(name),
        "secondary": s_picks,
    })
}

fn spells_of(p: &Value, static_data: &StaticData) -> Vec<String> {
    [p["summoner1Id"].as_i64(), p["summoner2Id"].as_i64()]
        .into_iter()
        .flatten()
        .filter(|&id| id > 0)
        .map(|id| {
            static_data
                .spells
                .get(&id.to_string())
                .cloned()
                .unwrap_or_else(|| format!("spell {id}"))
        })
        .collect()
}

fn team_totals(m: &Value, team_id: i64) -> (f64, f64, f64) {
    let mut kills = 0.0;
    let mut damage = 0.0;
    let mut gold = 0.0;
    if let Some(parts) = m["info"]["participants"].as_array() {
        for x in parts {
            if x["teamId"].as_i64() == Some(team_id) {
                kills += x["kills"].as_f64().unwrap_or(0.0);
                damage += x["totalDamageDealtToChampions"].as_f64().unwrap_or(0.0);
                gold += x["goldEarned"].as_f64().unwrap_or(0.0);
            }
        }
    }
    (kills, damage, gold)
}

fn pct_val(num: f64, den: f64) -> Value {
    if den > 0.0 {
        json!(round_dec(100.0 * num / den, 0))
    } else {
        Value::Null
    }
}

fn iso_from_ms(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default()
}

pub fn summarize_match(m: &Value, puuid: &str, static_data: &StaticData) -> Result<Value, String> {
    let p = find_player(m, puuid)?;
    let info = &m["info"];
    let duration_sec = info["gameDuration"].as_f64().unwrap_or(1.0).max(1.0);
    let minutes = duration_sec / 60.0;
    let team_id = p["teamId"].as_i64().unwrap_or(100);
    let (t_kills, t_dmg, _) = team_totals(m, team_id);
    let opp = lane_opponent(m, p);
    let cs = cs_of(p);
    let k = p["kills"].as_i64().unwrap_or(0);
    let d = p["deaths"].as_i64().unwrap_or(0);
    let a = p["assists"].as_i64().unwrap_or(0);
    Ok(json!({
        "matchId": m["metadata"]["matchId"],
        "playedAt": iso_from_ms(info["gameCreation"].as_i64().unwrap_or(0)),
        "queue": queue_name(info["queueId"].as_i64().unwrap_or(0)),
        "durationMin": round_dec(minutes, 1),
        "remake": is_remake(m, p),
        "win": p["win"].as_bool().unwrap_or(false),
        "champion": p["championName"],
        "role": role_of(p),
        "vs": opp.and_then(|o| o["championName"].as_str()),
        "kda": format!("{k}/{d}/{a}"),
        "kdaRatio": kda_ratio_of(p),
        "killParticipation": pct_val((k + a) as f64, t_kills),
        "cs": cs,
        "csPerMin": round_dec(cs as f64 / minutes, 1),
        "goldPerMin": round_dec(p["goldEarned"].as_f64().unwrap_or(0.0) / minutes, 0),
        "damageToChamps": p["totalDamageDealtToChampions"],
        "damageShare": pct_val(p["totalDamageDealtToChampions"].as_f64().unwrap_or(0.0), t_dmg),
        "visionScore": p["visionScore"],
        "visionPerMin": round_dec(p["visionScore"].as_f64().unwrap_or(0.0) / minutes, 2),
        "controlWardsBought": p["visionWardsBoughtInGame"].as_i64().unwrap_or(0),
        "items": item_names(p, static_data),
    }))
}

fn scoreboard_row(p: &Value, minutes: f64, static_data: &StaticData) -> Value {
    let cs = cs_of(p);
    let k = p["kills"].as_i64().unwrap_or(0);
    let d = p["deaths"].as_i64().unwrap_or(0);
    let a = p["assists"].as_i64().unwrap_or(0);
    let riot_id = p["riotIdGameName"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|n| format!("{}#{}", n, p["riotIdTagline"].as_str().unwrap_or("")));
    json!({
        "champion": p["championName"],
        "role": role_of(p),
        "riotId": riot_id,
        "kda": format!("{k}/{d}/{a}"),
        "level": p["champLevel"],
        "cs": cs,
        "csPerMin": round_dec(cs as f64 / minutes, 1),
        "gold": p["goldEarned"],
        "damageToChamps": p["totalDamageDealtToChampions"],
        "damageTaken": p["totalDamageTaken"],
        "visionScore": p["visionScore"],
        "items": item_names(p, static_data),
    })
}

pub fn match_detail(m: &Value, puuid: &str, static_data: &StaticData) -> Result<Value, String> {
    let p = find_player(m, puuid)?;
    let info = &m["info"];
    let duration_sec = info["gameDuration"].as_f64().unwrap_or(1.0).max(1.0);
    let minutes = duration_sec / 60.0;
    let opp = lane_opponent(m, p);
    let team_id = p["teamId"].as_i64().unwrap_or(100);
    let (t_kills, t_dmg, t_gold) = team_totals(m, team_id);

    let detail_of = |x: &Value| -> Value {
        let mut row = scoreboard_row(x, minutes, static_data);
        let obj = row.as_object_mut().unwrap();
        let ch = &x["challenges"];
        obj.insert("runes".into(), runes_of(x, static_data));
        obj.insert("summonerSpells".into(), json!(spells_of(x, static_data)));
        obj.insert(
            "goldPerMin".into(),
            json!(round_dec(x["goldEarned"].as_f64().unwrap_or(0.0) / minutes, 0)),
        );
        obj.insert(
            "damagePerMin".into(),
            json!(round_dec(
                x["totalDamageDealtToChampions"].as_f64().unwrap_or(0.0) / minutes,
                0
            )),
        );
        obj.insert("damageToObjectives".into(), x["damageDealtToObjectives"].clone());
        obj.insert("damageToTurrets".into(), x["damageDealtToTurrets"].clone());
        obj.insert("turretTakedowns".into(), x["turretTakedowns"].clone());
        obj.insert("wardsPlaced".into(), x["wardsPlaced"].clone());
        obj.insert("wardsKilled".into(), x["wardsKilled"].clone());
        obj.insert(
            "controlWardsBought".into(),
            x["visionWardsBoughtInGame"].clone(),
        );
        obj.insert("timeSpentDeadSec".into(), x["totalTimeSpentDead"].clone());
        obj.insert(
            "timeDeadPct".into(),
            pct_val(x["totalTimeSpentDead"].as_f64().unwrap_or(0.0), duration_sec),
        );
        obj.insert("ccScore".into(), x["timeCCingOthers"].clone());
        obj.insert("largestMultiKill".into(), x["largestMultiKill"].clone());
        obj.insert(
            "firstBlood".into(),
            json!(
                x["firstBloodKill"].as_bool().unwrap_or(false)
                    || x["firstBloodAssist"].as_bool().unwrap_or(false)
            ),
        );
        obj.insert("soloKills".into(), ch["soloKills"].clone());
        obj.insert("turretPlates".into(), ch["turretPlatesTaken"].clone());
        obj.insert("csAt10".into(), ch["laneMinionsFirst10Minutes"].clone());
        obj.insert("skillshotsHit".into(), ch["skillshotsHit"].clone());
        obj.insert("skillshotsDodged".into(), ch["skillshotsDodged"].clone());
        row
    };

    let mut player_obj = detail_of(p);
    if let Some(obj) = player_obj.as_object_mut() {
        let k = p["kills"].as_f64().unwrap_or(0.0);
        let a = p["assists"].as_f64().unwrap_or(0.0);
        obj.insert("killParticipation".into(), pct_val(k + a, t_kills));
        obj.insert(
            "damageShare".into(),
            pct_val(p["totalDamageDealtToChampions"].as_f64().unwrap_or(0.0), t_dmg),
        );
        obj.insert(
            "goldShare".into(),
            pct_val(p["goldEarned"].as_f64().unwrap_or(0.0), t_gold),
        );
        let ch = &p["challenges"];
        if let Some(v) = ch["maxCsAdvantageOnLaneOpponent"].as_f64() {
            obj.insert("maxCsLeadOverLaneOpponent".into(), json!(round_dec(v, 0)));
        }
        obj.insert(
            "maxLevelLeadOverLaneOpponent".into(),
            ch["maxLevelLeadLaneOpponent"].clone(),
        );
    }

    let teams: Vec<Value> = info["teams"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|t| {
                    let tid = t["teamId"].as_i64().unwrap_or(100);
                    let o = &t["objectives"];
                    let (tk, _, tg) = team_totals(m, tid);
                    let players: Vec<Value> = info["participants"]
                        .as_array()
                        .map(|ps| {
                            ps.iter()
                                .filter(|x| x["teamId"].as_i64() == Some(tid))
                                .map(|x| scoreboard_row(x, minutes, static_data))
                                .collect()
                        })
                        .unwrap_or_default();
                    json!({
                        "side": if tid == 100 { "blue" } else { "red" },
                        "isPlayersTeam": tid == team_id,
                        "win": t["win"].as_bool().unwrap_or(false),
                        "kills": tk as i64,
                        "gold": tg as i64,
                        "objectives": {
                            "towers": o["tower"]["kills"],
                            "dragons": o["dragon"]["kills"],
                            "barons": o["baron"]["kills"],
                            "heralds": o["riftHerald"]["kills"],
                            "voidGrubs": o["horde"]["kills"],
                            "atakhan": o["atakhan"]["kills"],
                            "inhibitors": o["inhibitor"]["kills"],
                            "firstBlood": o["champion"]["first"],
                            "firstTower": o["tower"]["first"],
                            "firstDragon": o["dragon"]["first"],
                        },
                        "players": players,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut out = summarize_match(m, puuid, static_data)?;
    let patch: String = info["gameVersion"]
        .as_str()
        .unwrap_or("")
        .split('.')
        .take(2)
        .collect::<Vec<_>>()
        .join(".");
    if let Some(obj) = out.as_object_mut() {
        obj.insert("patch".into(), json!(patch));
        obj.insert("side".into(), json!(if team_id == 100 { "blue" } else { "red" }));
        obj.insert(
            "endedInSurrender".into(),
            json!(p["gameEndedInSurrender"].as_bool().unwrap_or(false)),
        );
        obj.insert("player".into(), player_obj);
        obj.insert(
            "laneOpponent".into(),
            opp.map(detail_of).unwrap_or(Value::Null),
        );
        obj.insert("teams".into(), json!(teams));
    }
    Ok(out)
}

// ---- timeline & zones ---------------------------------------------------------

const MAP: f64 = 14800.0;

pub fn zone_of(pos: &Value, team_id: i64) -> Option<String> {
    let x = pos["x"].as_f64()?;
    let y = pos["y"].as_f64()?;
    let blue_half = x + y < MAP;
    let side = if blue_half == (team_id == 100) {
        "own"
    } else {
        "enemy"
    };
    if x < 3500.0 && y < 3500.0 {
        return Some(if team_id == 100 { "own base" } else { "enemy base" }.to_string());
    }
    if x > MAP - 3500.0 && y > MAP - 3500.0 {
        return Some(if team_id == 200 { "own base" } else { "enemy base" }.to_string());
    }
    let area = if x < 2400.0 || y > MAP - 2400.0 {
        "top lane"
    } else if y < 2400.0 || x > MAP - 2400.0 {
        "bot lane"
    } else if (x - y).abs() < 1300.0 {
        "mid lane"
    } else if (x + y - MAP).abs() < 1400.0 {
        return Some(if y > x { "top river" } else { "bot river" }.to_string());
    } else if y > x {
        "top jungle"
    } else {
        "bot jungle"
    };
    Some(format!("{side} {area}"))
}

pub fn phase_of(ms: i64) -> &'static str {
    if ms < 14 * 60_000 {
        "early"
    } else if ms < 25 * 60_000 {
        "mid"
    } else {
        "late"
    }
}

pub fn participant_id(timeline: &Value, puuid: &str) -> Result<i64, String> {
    timeline["info"]["participants"]
        .as_array()
        .and_then(|arr| arr.iter().find(|x| x["puuid"].as_str() == Some(puuid)))
        .and_then(|x| x["participantId"].as_i64())
        .ok_or_else(|| "Player not found in timeline.".to_string())
}

#[derive(Debug, Clone, Copy)]
pub struct FrameStats {
    pub gold: i64,
    pub xp: i64,
    pub level: i64,
    pub cs: i64,
}

pub fn frame_stats(frame: &Value, id: i64) -> Option<FrameStats> {
    let f = frame.get("participantFrames")?.get(id.to_string())?;
    Some(FrameStats {
        gold: f["totalGold"].as_i64().unwrap_or(0),
        xp: f["xp"].as_i64().unwrap_or(0),
        level: f["level"].as_i64().unwrap_or(1),
        cs: f["minionsKilled"].as_i64().unwrap_or(0)
            + f["jungleMinionsKilled"].as_i64().unwrap_or(0),
    })
}

fn team_of_pid(pid: i64) -> i64 {
    if pid <= 5 { 100 } else { 200 }
}

pub fn checkpoints(
    timeline: &Value,
    id: i64,
    opp_id: Option<i64>,
    minutes: &[usize],
) -> Vec<Value> {
    let Some(frames) = timeline["info"]["frames"].as_array() else {
        return vec![];
    };
    let mut out = Vec::new();
    for &m in minutes {
        let Some(frame) = frames.get(m) else { break };
        let Some(me) = frame_stats(frame, id) else { break };
        let mut row = json!({
            "minute": m,
            "cs": me.cs,
            "gold": me.gold,
            "level": me.level,
        });
        if let Some(oid) = opp_id {
            if let Some(opp) = frame_stats(frame, oid) {
                row["csDiff"] = json!(me.cs - opp.cs);
                row["goldDiff"] = json!(me.gold - opp.gold);
                row["xpDiff"] = json!(me.xp - opp.xp);
            }
        }
        let mut team_gold: i64 = 0;
        if let Some(pfs) = frame["participantFrames"].as_object() {
            for (pid_s, f) in pfs {
                if let Ok(pid) = pid_s.parse::<i64>() {
                    let sign = if team_of_pid(pid) == team_of_pid(id) { 1 } else { -1 };
                    team_gold += sign * f["totalGold"].as_i64().unwrap_or(0);
                }
            }
        }
        row["teamGoldDiff"] = json!(team_gold);
        out.push(row);
    }
    out
}

fn death_kind(event: &Value, phase: &str) -> &'static str {
    let killer_id = event["killerId"].as_i64().unwrap_or(0);
    if killer_id == 0 {
        return "executed";
    }
    let assists = event["assistingParticipantIds"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    let attackers = 1 + assists;
    if attackers == 1 {
        return "solo-killed";
    }
    if phase == "early" {
        return if attackers == 2 {
            "ganked or 2v1"
        } else {
            "dove or collapsed on"
        };
    }
    if attackers >= 4 {
        "teamfight"
    } else {
        "skirmish or pick"
    }
}

pub fn analyze_timeline(
    m: &Value,
    timeline: &Value,
    puuid: &str,
    static_data: &StaticData,
) -> Result<Value, String> {
    let p = find_player(m, puuid)?;
    let id = participant_id(timeline, puuid)?;
    let opp = lane_opponent(m, p);
    let opp_id = opp.and_then(|o| o["puuid"].as_str().and_then(|u| participant_id(timeline, u).ok()));
    let team_id = p["teamId"].as_i64().unwrap_or(100);

    let mut champ_by_pid: HashMap<i64, String> = HashMap::new();
    if let Some(tps) = timeline["info"]["participants"].as_array() {
        for tp in tps {
            if let (Some(pid), Some(u)) = (tp["participantId"].as_i64(), tp["puuid"].as_str()) {
                let name = m["info"]["participants"]
                    .as_array()
                    .and_then(|arr| arr.iter().find(|x| x["puuid"].as_str() == Some(u)))
                    .and_then(|x| x["championName"].as_str())
                    .map(String::from)
                    .unwrap_or_else(|| format!("player {pid}"));
                champ_by_pid.insert(pid, name);
            }
        }
    }

    let empty_frames = vec![];
    let frames = timeline["info"]["frames"].as_array().unwrap_or(&empty_frames);

    let mut deaths = Vec::new();
    let mut kills = Vec::new();
    let mut objectives = Vec::new();
    let mut purchases: Vec<(i64, String, f64, Vec<String>)> = Vec::new();
    let mut skill_order = String::new();
    let mut wards_placed = 0i64;
    let mut wards_killed = 0i64;
    let mut control_placed = 0i64;
    let mut wards_early = 0i64;
    let mut wards_mid = 0i64;
    let mut wards_late = 0i64;
    let mut ward_events: Vec<Value> = Vec::new();
    let mut ward_timestamps: Vec<i64> = Vec::new();

    for (frame_idx, frame) in frames.iter().enumerate() {
        let Some(events) = frame["events"].as_array() else { continue };
        for e in events {
            let ts = e["timestamp"].as_i64().unwrap_or(0);
            let phase = phase_of(ts);
            match e["type"].as_str().unwrap_or("") {
                "CHAMPION_KILL" => {
                    let assists: Vec<i64> = e["assistingParticipantIds"]
                        .as_array()
                        .map(|a| a.iter().filter_map(|v| v.as_i64()).collect())
                        .unwrap_or_default();
                    let killer_id = e["killerId"].as_i64().unwrap_or(0);
                    let victim_id = e["victimId"].as_i64().unwrap_or(0);
                    if victim_id == id {
                        let me = frame_stats(frame, id);
                        let them = opp_id.and_then(|oid| frame_stats(frame, oid));
                        let killed_by = if killer_id > 0 {
                            champ_by_pid
                                .get(&killer_id)
                                .cloned()
                                .unwrap_or_else(|| format!("player {killer_id}"))
                        } else {
                            "tower/minions/monster".to_string()
                        };
                        let assisted_by: Vec<String> = assists
                            .iter()
                            .map(|a| {
                                champ_by_pid
                                    .get(a)
                                    .cloned()
                                    .unwrap_or_else(|| format!("player {a}"))
                            })
                            .collect();
                        let mut d_obj = json!({
                            "time": clock(ts),
                            "minute": round_dec(ts as f64 / 60000.0, 2),
                            "x": e["position"]["x"],
                            "y": e["position"]["y"],
                            "phase": phase,
                            "kind": death_kind(e, phase),
                            "killedBy": killed_by,
                            "assistedBy": assisted_by,
                            "zone": zone_of(&e["position"], team_id),
                            "shutdownGoldGiven": e["shutdownBounty"].as_i64().unwrap_or(0),
                        });
                        if let (Some(me_s), Some(th_s)) = (me, them) {
                            d_obj["goldDiffVsLaner"] = json!(me_s.gold - th_s.gold);
                            d_obj["levelDiffVsLaner"] = json!(me_s.level - th_s.level);
                        }
                        deaths.push(d_obj);
                    } else if killer_id == id || assists.contains(&id) {
                        let ktype = if killer_id == id {
                            if assists.is_empty() { "solo kill" } else { "kill" }
                        } else {
                            "assist"
                        };
                        kills.push(json!({
                            "time": clock(ts),
                            "minute": round_dec(ts as f64 / 60000.0, 2),
                            "x": e["position"]["x"],
                            "y": e["position"]["y"],
                            "phase": phase,
                            "type": ktype,
                            "victim": champ_by_pid.get(&victim_id).cloned().unwrap_or_default(),
                            "zone": zone_of(&e["position"], team_id),
                        }));
                    }
                }
                "ELITE_MONSTER_KILL" => {
                    let mine = e["killerTeamId"].as_i64() == Some(team_id);
                    let raw_obj = e["monsterSubType"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .or_else(|| e["monsterType"].as_str())
                        .unwrap_or("");
                    let obj_name = raw_obj
                        .to_lowercase()
                        .replace('_', " ")
                        .replace("horde", "void grub");
                    let involved = e["killerId"].as_i64() == Some(id)
                        || e["assistingParticipantIds"]
                            .as_array()
                            .map(|a| a.iter().any(|v| v.as_i64() == Some(id)))
                            .unwrap_or(false);
                    objectives.push(json!({
                        "time": clock(ts),
                        "minute": round_dec(ts as f64 / 60000.0, 2),
                        "team": if mine { "ally" } else { "enemy" },
                        "objective": obj_name,
                        "playerInvolved": involved,
                    }));
                }
                "BUILDING_KILL" => {
                    let lost_team = e["teamId"].as_i64().unwrap_or(0);
                    let lane = e["laneType"]
                        .as_str()
                        .unwrap_or("")
                        .replace("_LANE", "")
                        .to_lowercase();
                    let btype = e["towerType"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .or_else(|| e["buildingType"].as_str())
                        .unwrap_or("")
                        .replace("_BUILDING", "")
                        .replace("_TURRET", " turret")
                        .to_lowercase();
                    let involved = e["killerId"].as_i64() == Some(id)
                        || e["assistingParticipantIds"]
                            .as_array()
                            .map(|a| a.iter().any(|v| v.as_i64() == Some(id)))
                            .unwrap_or(false);
                    objectives.push(json!({
                        "time": clock(ts),
                        "minute": round_dec(ts as f64 / 60000.0, 2),
                        "team": if lost_team == team_id { "enemy" } else { "ally" },
                        "objective": format!("{lane} {btype}").trim().to_string(),
                        "playerInvolved": involved,
                    }));
                }
                "ITEM_PURCHASED" => {
                    if e["participantId"].as_i64() == Some(id) {
                        let item_id = e["itemId"].as_i64().unwrap_or(0);
                        let name = static_data
                            .items
                            .get(&item_id.to_string())
                            .cloned()
                            .unwrap_or_else(|| format!("item {item_id}"));
                        if let Some(last) = purchases.last_mut() {
                            if ts - last.0 < 20_000 {
                                last.0 = ts;
                                last.3.push(name);
                                continue;
                            }
                        }
                        purchases.push((ts, clock(ts), round_dec(ts as f64 / 60000.0, 2), vec![name]));
                    }
                }
                "ITEM_UNDO" => {
                    if e["participantId"].as_i64() == Some(id) {
                        if let Some(last) = purchases.last_mut() {
                            last.3.pop();
                        }
                    }
                }
                "SKILL_LEVEL_UP" => {
                    if e["participantId"].as_i64() == Some(id) {
                        let slot = e["skillSlot"].as_i64().unwrap_or(0);
                        let ch = match slot {
                            1 => 'Q',
                            2 => 'W',
                            3 => 'E',
                            4 => 'R',
                            _ => '?',
                        };
                        skill_order.push(ch);
                    }
                }
                "WARD_PLACED" => {
                    let wtype = e["wardType"].as_str().unwrap_or("");
                    if e["creatorId"].as_i64() == Some(id) && wtype != "UNDEFINED" {
                        wards_placed += 1;
                        match phase {
                            "early" => wards_early += 1,
                            "mid" => wards_mid += 1,
                            _ => wards_late += 1,
                        }
                        if wtype == "CONTROL_WARD" {
                            control_placed += 1;
                        }
                        ward_timestamps.push(ts);
                        let approx_zone = frames
                            .get(frame_idx)
                            .and_then(|fr| fr["participantFrames"][id.to_string()].get("position"))
                            .and_then(|pos| zone_of(pos, team_id));
                        ward_events.push(json!({
                            "time": clock(ts),
                            "minute": round_dec(ts as f64 / 60000.0, 2),
                            "phase": phase,
                            "wardType": wtype,
                            "approxZone": approx_zone,
                        }));
                    }
                }
                "WARD_KILL" => {
                    if e["killerId"].as_i64() == Some(id) {
                        wards_killed += 1;
                    }
                }
                _ => {}
            }
        }
    }

    // Detect ward droughts >= 4.5 minutes
    let mut ward_droughts: Vec<Value> = Vec::new();
    let end_ms = m["info"]["gameDuration"].as_i64().unwrap_or(0) * 1000;
    for pair in ward_timestamps.windows(2) {
        let gap_min = (pair[1] - pair[0]) as f64 / 60000.0;
        if gap_min >= 4.5 {
            ward_droughts.push(json!({
                "from": clock(pair[0]),
                "to": clock(pair[1]),
                "minutes": round_dec(gap_min, 1),
            }));
        }
    }
    if let Some(&last_ts) = ward_timestamps.last() {
        let tail_min = (end_ms - last_ts) as f64 / 60000.0;
        if tail_min >= 4.5 {
            ward_droughts.push(json!({
                "from": clock(last_ts),
                "to": clock(end_ms),
                "minutes": round_dec(tail_min, 1),
            }));
        }
    }

    let mut early_d = 0;
    let mut mid_d = 0;
    let mut late_d = 0;
    for d in &deaths {
        match d["phase"].as_str().unwrap_or("") {
            "early" => early_d += 1,
            "mid" => mid_d += 1,
            _ => late_d += 1,
        }
    }

    let shop_visits: Vec<Value> = purchases
        .into_iter()
        .filter(|x| !x.3.is_empty())
        .map(|(_, t, m, items)| json!({ "time": t, "minute": m, "items": items }))
        .collect();

    Ok(json!({
        "matchId": m["metadata"]["matchId"],
        "champion": p["championName"],
        "role": role_of(p),
        "laneOpponent": opp.and_then(|o| o["championName"].as_str()),
        "win": p["win"].as_bool().unwrap_or(false),
        "durationMin": round_dec(m["info"]["gameDuration"].as_f64().unwrap_or(0.0) / 60.0, 1),
        "checkpoints": checkpoints(timeline, id, opp_id, &[5, 10, 15, 20]),
        "deaths": deaths,
        "deathsByPhase": { "early": early_d, "mid": mid_d, "late": late_d },
        "killsAndAssists": kills,
        "objectives": objectives,
        "shopVisits": shop_visits,
        "skillOrder": skill_order,
        "wards": {
            "placed": wards_placed,
            "killed": wards_killed,
            "controlPlaced": control_placed,
            "placedByPhase": { "early": wards_early, "mid": wards_mid, "late": wards_late },
            "events": ward_events,
            "droughts": ward_droughts,
        },
        "notes": "Zones are approximate. Phases: early <14:00, mid 14:00-25:00, late >25:00. Diffs are player minus lane opponent.",
    }))
}

// ---- per-game compact record & habit aggregation ------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeathEvent {
    pub minute: f64,
    pub phase: String,
    pub kind: String,
    pub zone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRecord {
    pub match_id: String,
    pub start: i64,
    pub end: i64,
    pub queue: String,
    pub remake: bool,
    pub win: bool,
    pub champion: String,
    pub role: Option<String>,
    pub minutes: f64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub cs_per_min: f64,
    pub gold_per_min: f64,
    pub damage_per_min: f64,
    pub damage_share: Option<f64>,
    pub kill_participation: Option<f64>,
    pub vision_per_min: f64,
    pub control_wards: i64,
    pub time_dead_pct: f64,
    pub kda: String,
    pub vs: Option<String>,
    pub cs_at_10: Option<f64>,
    pub cs_diff_at_10: Option<f64>,
    pub gold_diff_at_10: Option<f64>,
    pub gold_diff_at_15: Option<f64>,
    pub xp_diff_at_15: Option<f64>,
    pub team_gold_diff_at_15: Option<f64>,
    pub death_events: Option<Vec<DeathEvent>>,
}

pub fn game_record(
    m: &Value,
    puuid: &str,
    timeline: Option<&Value>,
) -> Result<GameRecord, String> {
    let p = find_player(m, puuid)?;
    let info = &m["info"];
    let duration_sec = info["gameDuration"].as_f64().unwrap_or(1.0).max(1.0);
    let minutes = duration_sec / 60.0;
    let team_id = p["teamId"].as_i64().unwrap_or(100);
    let (t_kills, t_dmg, _) = team_totals(m, team_id);
    let start = info["gameCreation"].as_i64().unwrap_or(0);
    let end = info["gameEndTimestamp"]
        .as_i64()
        .unwrap_or(start + (duration_sec as i64) * 1000);
    let kills = p["kills"].as_i64().unwrap_or(0);
    let deaths = p["deaths"].as_i64().unwrap_or(0);
    let assists = p["assists"].as_i64().unwrap_or(0);
    let dmg = p["totalDamageDealtToChampions"].as_f64().unwrap_or(0.0);

    let mut rec = GameRecord {
        match_id: m["metadata"]["matchId"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        start,
        end,
        queue: queue_name(info["queueId"].as_i64().unwrap_or(0)),
        remake: is_remake(m, p),
        win: p["win"].as_bool().unwrap_or(false),
        champion: p["championName"].as_str().unwrap_or("Unknown").to_string(),
        role: role_of(p),
        minutes,
        kills,
        deaths,
        assists,
        cs_per_min: cs_of(p) as f64 / minutes,
        gold_per_min: p["goldEarned"].as_f64().unwrap_or(0.0) / minutes,
        damage_per_min: dmg / minutes,
        damage_share: if t_dmg > 0.0 { Some(100.0 * dmg / t_dmg) } else { None },
        kill_participation: if t_kills > 0.0 {
            Some(100.0 * (kills + assists) as f64 / t_kills)
        } else {
            None
        },
        vision_per_min: p["visionScore"].as_f64().unwrap_or(0.0) / minutes,
        control_wards: p["visionWardsBoughtInGame"].as_i64().unwrap_or(0),
        time_dead_pct: 100.0 * p["totalTimeSpentDead"].as_f64().unwrap_or(0.0) / duration_sec,
        kda: format!("{kills}/{deaths}/{assists}"),
        vs: lane_opponent(m, p)
            .and_then(|o| o["championName"].as_str())
            .map(String::from),
        cs_at_10: None,
        cs_diff_at_10: None,
        gold_diff_at_10: None,
        gold_diff_at_15: None,
        xp_diff_at_15: None,
        team_gold_diff_at_15: None,
        death_events: None,
    };

    if let Some(tl) = timeline {
        if let Ok(pid) = participant_id(tl, puuid) {
            let opp = lane_opponent(m, p);
            let opp_id = opp.and_then(|o| o["puuid"].as_str().and_then(|u| participant_id(tl, u).ok()));
            for cp in checkpoints(tl, pid, opp_id, &[10, 15]) {
                match cp["minute"].as_i64() {
                    Some(10) => {
                        rec.cs_at_10 = cp["cs"].as_f64();
                        rec.cs_diff_at_10 = cp["csDiff"].as_f64();
                        rec.gold_diff_at_10 = cp["goldDiff"].as_f64();
                    }
                    Some(15) => {
                        rec.gold_diff_at_15 = cp["goldDiff"].as_f64();
                        rec.xp_diff_at_15 = cp["xpDiff"].as_f64();
                        rec.team_gold_diff_at_15 = cp["teamGoldDiff"].as_f64();
                    }
                    _ => {}
                }
            }
            let mut devs = Vec::new();
            if let Some(frames) = tl["info"]["frames"].as_array() {
                for frame in frames {
                    if let Some(events) = frame["events"].as_array() {
                        for e in events {
                            if e["type"].as_str() == Some("CHAMPION_KILL")
                                && e["victimId"].as_i64() == Some(pid)
                            {
                                let ts = e["timestamp"].as_i64().unwrap_or(0);
                                let phase = phase_of(ts);
                                devs.push(DeathEvent {
                                    minute: ts as f64 / 60000.0,
                                    phase: phase.to_string(),
                                    kind: death_kind(e, phase).to_string(),
                                    zone: zone_of(&e["position"], team_id),
                                });
                            }
                        }
                    }
                }
            }
            rec.death_events = Some(devs);
        }
    }

    Ok(rec)
}

fn avg_opt(vals: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let mut sum = 0.0;
    let mut n = 0usize;
    for v in vals.flatten() {
        if v.is_finite() {
            sum += v;
            n += 1;
        }
    }
    if n > 0 { Some(sum / n as f64) } else { None }
}

fn round_opt(v: Option<f64>, d: i32) -> Value {
    match v {
        Some(x) if x.is_finite() => json!(round_dec(x, d)),
        _ => Value::Null,
    }
}

fn stat_block(games: &[&GameRecord]) -> Value {
    let n = games.len();
    if n == 0 {
        return json!({ "games": 0 });
    }
    let nf = n as f64;
    let wins = games.iter().filter(|g| g.win).count();
    let k: i64 = games.iter().map(|g| g.kills).sum();
    let d: i64 = games.iter().map(|g| g.deaths).sum();
    let a: i64 = games.iter().map(|g| g.assists).sum();
    json!({
        "games": n,
        "wins": wins,
        "winRate": pct_val(wins as f64, nf),
        "kda": format!("{}/{}/{}", round_dec(k as f64 / nf, 1), round_dec(d as f64 / nf, 1), round_dec(a as f64 / nf, 1)),
        "kdaRatio": round_dec((k + a) as f64 / (d.max(1) as f64), 2),
        "csPerMin": round_opt(avg_opt(games.iter().map(|g| Some(g.cs_per_min))), 1),
        "goldPerMin": round_opt(avg_opt(games.iter().map(|g| Some(g.gold_per_min))), 0),
        "damagePerMin": round_opt(avg_opt(games.iter().map(|g| Some(g.damage_per_min))), 0),
        "damageShare": round_opt(avg_opt(games.iter().map(|g| g.damage_share)), 0),
        "killParticipation": round_opt(avg_opt(games.iter().map(|g| g.kill_participation)), 0),
        "visionPerMin": round_opt(avg_opt(games.iter().map(|g| Some(g.vision_per_min))), 2),
        "controlWardsPerGame": round_opt(avg_opt(games.iter().map(|g| Some(g.control_wards as f64))), 1),
        "timeDeadPct": round_opt(avg_opt(games.iter().map(|g| Some(g.time_dead_pct))), 1),
        "avgGameMin": round_opt(avg_opt(games.iter().map(|g| Some(g.minutes))), 1),
    })
}

fn record_block(games: &[&GameRecord]) -> Value {
    let wins = games.iter().filter(|g| g.win).count();
    json!({
        "games": games.len(),
        "wins": wins,
        "winRate": pct_val(wins as f64, games.len() as f64),
    })
}

fn top_counts(values: &[String], limit: usize) -> Vec<Value> {
    let total = values.len() as f64;
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for v in values {
        if !v.is_empty() {
            *counts.entry(v.as_str()).or_insert(0) += 1;
        }
    }
    let mut pairs: Vec<(&str, usize)> = counts.into_iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    pairs
        .into_iter()
        .take(limit)
        .map(|(name, count)| json!({ "name": name, "count": count, "pct": pct_val(count as f64, total) }))
        .collect()
}

pub fn aggregate_habits(records: &[GameRecord]) -> Value {
    let remakes = records.iter().filter(|g| g.remake).count();
    let mut games: Vec<&GameRecord> = records.iter().filter(|g| !g.remake).collect();
    games.sort_by_key(|g| g.start);
    if games.is_empty() {
        return json!({
            "games": 0,
            "remakesExcluded": remakes,
            "note": "No completed games in this sample."
        });
    }

    let mut queues: BTreeMap<String, usize> = BTreeMap::new();
    for g in &games {
        *queues.entry(g.queue.clone()).or_insert(0) += 1;
    }

    let wins_vec: Vec<&GameRecord> = games.iter().copied().filter(|g| g.win).collect();
    let losses_vec: Vec<&GameRecord> = games.iter().copied().filter(|g| !g.win).collect();

    let mut by_champ_map: HashMap<&str, Vec<&GameRecord>> = HashMap::new();
    let mut by_role_map: HashMap<&str, Vec<&GameRecord>> = HashMap::new();
    for &g in &games {
        by_champ_map.entry(g.champion.as_str()).or_default().push(g);
        if let Some(ref r) = g.role {
            by_role_map.entry(r.as_str()).or_default().push(g);
        }
    }
    let unique_champs = by_champ_map.len();
    let mut by_champion: Vec<Value> = by_champ_map
        .into_iter()
        .map(|(c, gs)| {
            let mut b = stat_block(&gs);
            b.as_object_mut().unwrap().insert("champion".into(), json!(c));
            b
        })
        .collect();
    by_champion.sort_by(|a, b| b["games"].as_u64().cmp(&a["games"].as_u64()));
    by_champion.truncate(10);

    let top3_games: usize = by_champion
        .iter()
        .take(3)
        .map(|c| c["games"].as_u64().unwrap_or(0) as usize)
        .sum();

    let mut by_role: Vec<Value> = by_role_map
        .into_iter()
        .map(|(r, gs)| {
            let mut b = stat_block(&gs);
            b.as_object_mut().unwrap().insert("role".into(), json!(r));
            b
        })
        .collect();
    by_role.sort_by(|a, b| b["games"].as_u64().cmp(&a["games"].as_u64()));

    let mut len_map: BTreeMap<&str, Vec<&GameRecord>> = BTreeMap::new();
    for &g in &games {
        let b = if g.minutes < 25.0 {
            "under 25 min"
        } else if g.minutes < 35.0 {
            "25-35 min"
        } else {
            "over 35 min"
        };
        len_map.entry(b).or_default().push(g);
    }
    let by_game_length: Map<String, Value> = len_map
        .into_iter()
        .map(|(k, v)| (k.to_string(), record_block(&v)))
        .collect();

    // Sessions & tilt
    let mut sessions: Vec<Vec<&GameRecord>> = Vec::new();
    for &g in &games {
        if let Some(last) = sessions.last_mut() {
            if g.start - last.last().unwrap().end < 45 * 60_000 {
                last.push(g);
                continue;
            }
        }
        sessions.push(vec![g]);
    }
    let mut after_win = Vec::new();
    let mut after_loss = Vec::new();
    let mut after_two_losses = Vec::new();
    let mut by_pos: BTreeMap<&str, Vec<&GameRecord>> = BTreeMap::new();
    for s in &sessions {
        for (i, &g) in s.iter().enumerate() {
            let slot = match i {
                0 => "1st game",
                1 => "2nd game",
                2 => "3rd game",
                _ => "4th+ game",
            };
            by_pos.entry(slot).or_default().push(g);
            if i == 0 {
                continue;
            }
            if s[i - 1].win {
                after_win.push(g);
            } else {
                after_loss.push(g);
            }
            if i >= 2 && !s[i - 1].win && !s[i - 2].win {
                after_two_losses.push(g);
            }
        }
    }
    let longest_session = sessions.iter().map(|s| s.len()).max().unwrap_or(0);
    let wr_by_pos: Map<String, Value> = by_pos
        .into_iter()
        .map(|(k, v)| (k.to_string(), record_block(&v)))
        .collect();

    let last_win = games.last().unwrap().win;
    let streak = games
        .iter()
        .rev()
        .take_while(|g| g.win == last_win)
        .count();
    let last10: String = games
        .iter()
        .rev()
        .take(10)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|g| if g.win { 'W' } else { 'L' })
        .collect();

    let mut out = json!({
        "sample": {
            "games": games.len(),
            "remakesExcluded": remakes,
            "from": iso_from_ms(games.first().unwrap().start).chars().take(10).collect::<String>(),
            "to": iso_from_ms(games.last().unwrap().start).chars().take(10).collect::<String>(),
            "queues": queues,
        },
        "overall": stat_block(&games),
        "byChampion": by_champion,
        "byRole": by_role,
        "championPool": {
            "uniqueChampions": unique_champs,
            "top3ShareOfGames": pct_val(top3_games as f64, games.len() as f64),
        },
        "byGameLength": by_game_length,
        "sessions": {
            "count": sessions.len(),
            "avgGamesPerSession": round_dec(games.len() as f64 / sessions.len().max(1) as f64, 1),
            "longestSession": longest_session,
            "winRateBySessionGame": wr_by_pos,
            "nextGameAfterWin": record_block(&after_win),
            "nextGameAfterLoss": record_block(&after_loss),
            "nextGameAfterTwoLosses": record_block(&after_two_losses),
        },
        "recentForm": {
            "last10": last10,
            "currentStreak": format!("{}{}", streak, if last_win { "W" } else { "L" }),
        },
        "caveats": [
            format!("Sample is {} games; treat splits with fewer than ~8 games as hints, not conclusions.", games.len()),
            "Zones and death kinds are heuristics from event positions and assist counts.",
        ],
    });

    if !wins_vec.is_empty() {
        out["inWins"] = stat_block(&wins_vec);
    }
    if !losses_vec.is_empty() {
        out["inLosses"] = stat_block(&losses_vec);
    }

    let timed: Vec<&GameRecord> = games
        .iter()
        .copied()
        .filter(|g| g.death_events.is_some())
        .collect();
    if !timed.is_empty() {
        let laned: Vec<&GameRecord> = timed
            .iter()
            .copied()
            .filter(|g| g.gold_diff_at_15.is_some())
            .collect();
        let ahead: Vec<&GameRecord> = laned
            .iter()
            .copied()
            .filter(|g| g.gold_diff_at_15.unwrap_or(0.0) >= 500.0)
            .collect();
        let behind: Vec<&GameRecord> = laned
            .iter()
            .copied()
            .filter(|g| g.gold_diff_at_15.unwrap_or(0.0) <= -500.0)
            .collect();
        let even: Vec<&GameRecord> = laned
            .iter()
            .copied()
            .filter(|g| g.gold_diff_at_15.unwrap_or(0.0).abs() < 500.0)
            .collect();

        let mut ahead_obj = record_block(&ahead);
        ahead_obj["meaning"] = json!("gold lead of 500+ over lane opponent at 15:00");
        let mut behind_obj = record_block(&behind);
        behind_obj["meaning"] = json!("gold deficit of 500+ at 15:00");

        out["laning"] = json!({
            "gamesWithLaneOpponent": laned.len(),
            "avgCsAt10": round_opt(avg_opt(timed.iter().map(|g| g.cs_at_10)), 1),
            "avgCsDiffAt10": round_opt(avg_opt(laned.iter().map(|g| g.cs_diff_at_10)), 1),
            "avgGoldDiffAt10": round_opt(avg_opt(laned.iter().map(|g| g.gold_diff_at_10)), 0),
            "avgGoldDiffAt15": round_opt(avg_opt(laned.iter().map(|g| g.gold_diff_at_15)), 0),
            "avgXpDiffAt15": round_opt(avg_opt(laned.iter().map(|g| g.xp_diff_at_15)), 0),
            "aheadAt15": ahead_obj,
            "evenAt15": record_block(&even),
            "behindAt15": behind_obj,
        });

        let all_deaths: Vec<&DeathEvent> = timed
            .iter()
            .flat_map(|g| g.death_events.as_deref().unwrap_or(&[]))
            .collect();
        let tn = timed.len() as f64;
        let early_n = all_deaths.iter().filter(|d| d.phase == "early").count();
        let mid_n = all_deaths.iter().filter(|d| d.phase == "mid").count();
        let late_n = all_deaths.iter().filter(|d| d.phase == "late").count();
        let first_deaths: Vec<f64> = timed
            .iter()
            .filter_map(|g| g.death_events.as_ref()?.first().map(|d| d.minute))
            .collect();
        let died_before_5 = first_deaths.iter().filter(|&&m| m < 5.0).count();
        let clean_early: Vec<&GameRecord> = timed
            .iter()
            .copied()
            .filter(|g| {
                g.death_events
                    .as_deref()
                    .unwrap_or(&[])
                    .iter()
                    .filter(|d| d.phase == "early")
                    .count()
                    <= 1
            })
            .collect();
        let rough_early: Vec<&GameRecord> = timed
            .iter()
            .copied()
            .filter(|g| {
                g.death_events
                    .as_deref()
                    .unwrap_or(&[])
                    .iter()
                    .filter(|d| d.phase == "early")
                    .count()
                    >= 3
            })
            .collect();

        let kinds: Vec<String> = all_deaths.iter().map(|d| d.kind.clone()).collect();
        let zones: Vec<String> = all_deaths.iter().filter_map(|d| d.zone.clone()).collect();
        let early_kinds: Vec<String> = all_deaths
            .iter()
            .filter(|d| d.phase == "early")
            .map(|d| d.kind.clone())
            .collect();

        out["deaths"] = json!({
            "gamesAnalyzed": timed.len(),
            "perGame": round_dec(all_deaths.len() as f64 / tn, 1),
            "perGameByPhase": {
                "early": round_dec(early_n as f64 / tn, 1),
                "mid": round_dec(mid_n as f64 / tn, 1),
                "late": round_dec(late_n as f64 / tn, 1),
            },
            "avgFirstDeathMinute": round_opt(avg_opt(first_deaths.into_iter().map(Some)), 1),
            "diedBefore5MinPct": pct_val(died_before_5 as f64, tn),
            "byKind": top_counts(&kinds, 6),
            "byZone": top_counts(&zones, 6),
            "earlyDeathsByKind": top_counts(&early_kinds, 6),
            "winRateWith0or1EarlyDeaths": record_block(&clean_early),
            "winRateWith3PlusEarlyDeaths": record_block(&rough_early),
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_is_relative_to_team() {
        let blue_base = json!({ "x": 1000, "y": 1000 });
        assert_eq!(zone_of(&blue_base, 100).as_deref(), Some("own base"));
        assert_eq!(zone_of(&blue_base, 200).as_deref(), Some("enemy base"));

        let bot_river = json!({ "x": 9600, "y": 5000 });
        assert_eq!(zone_of(&bot_river, 100).as_deref(), Some("bot river"));
        assert_eq!(zone_of(&bot_river, 200).as_deref(), Some("bot river"));
    }

    #[test]
    fn clock_formats_mm_ss() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(65_000), "1:05");
        assert_eq!(clock(840_000), "14:00");
    }
}
