// Visual game review payload: per-minute gold series, map coordinates, ward cadence, and key moments.
use crate::analysis::{
    analyze_timeline, clock, find_player, frame_stats, lane_opponent, match_detail, participant_id,
    round_dec,
};
use crate::riot::StaticData;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn team_of(pid: i64) -> i64 {
    if pid <= 5 { 100 } else { 200 }
}

pub fn minute_series(m: &Value, timeline: &Value, puuid: &str) -> Result<Vec<Value>, String> {
    let p = find_player(m, puuid)?;
    let id = participant_id(timeline, puuid)?;
    let opp = lane_opponent(m, p);
    let opp_id = opp.and_then(|o| o["puuid"].as_str().and_then(|u| participant_id(timeline, u).ok()));

    let Some(frames) = timeline["info"]["frames"].as_array() else {
        return Ok(vec![]);
    };
    let mut out = Vec::with_capacity(frames.len());
    for (minute, frame) in frames.iter().enumerate() {
        let Some(me) = frame_stats(frame, id) else { continue };
        let them = opp_id.and_then(|oid| frame_stats(frame, oid));
        let mut team_gold_diff = 0i64;
        if let Some(pfs) = frame["participantFrames"].as_object() {
            for (pid_s, f) in pfs {
                if let Ok(pid) = pid_s.parse::<i64>() {
                    let sign = if team_of(pid) == team_of(id) { 1 } else { -1 };
                    team_gold_diff += sign * f["totalGold"].as_i64().unwrap_or(0);
                }
            }
        }
        let pos = frame["participantFrames"][id.to_string()].get("position");
        out.push(json!({
            "minute": minute,
            "gold": me.gold,
            "cs": me.cs,
            "level": me.level,
            "goldDiff": them.map(|t| me.gold - t.gold),
            "csDiff": them.map(|t| me.cs - t.cs),
            "xpDiff": them.map(|t| me.xp - t.xp),
            "teamGoldDiff": team_gold_diff,
            "x": pos.and_then(|v| v["x"].as_i64()),
            "y": pos.and_then(|v| v["y"].as_i64()),
        }));
    }
    Ok(out)
}

fn count_names(names: &[String]) -> String {
    let mut map: BTreeMap<&str, usize> = BTreeMap::new();
    for n in names {
        *map.entry(n.as_str()).or_insert(0) += 1;
    }
    map.into_iter()
        .map(|(n, c)| if c > 1 { format!("{c} {n}s") } else { n.to_string() })
        .collect::<Vec<_>>()
        .join(" and ")
}

pub fn key_moments(tl: &Value, series: &[Value], limit: usize) -> Vec<Value> {
    let mut moments: Vec<(f64, Value)> = Vec::new();
    let deaths = tl["deaths"].as_array().cloned().unwrap_or_default();
    let objectives = tl["objectives"].as_array().cloned().unwrap_or_default();
    let ka = tl["killsAndAssists"].as_array().cloned().unwrap_or_default();

    for (i, d) in deaths.iter().enumerate() {
        let d_min = d["minute"].as_f64().unwrap_or(0.0);
        let killed_by = d["killedBy"].as_str().unwrap_or("enemy");
        let prev = if i > 0 { Some(&deaths[i - 1]) } else { None };
        let repeat = prev.filter(|pr| {
            pr["killedBy"].as_str() == Some(killed_by)
                && d_min - pr["minute"].as_f64().unwrap_or(0.0) <= 3.0
        });
        let lost: Vec<&Value> = objectives
            .iter()
            .filter(|o| {
                let om = o["minute"].as_f64().unwrap_or(0.0);
                o["team"].as_str() == Some("enemy") && om >= d_min && om - d_min <= 1.25
            })
            .collect();
        if repeat.is_none() && lost.is_empty() {
            continue;
        }
        let lost_names: Vec<String> = lost
            .iter()
            .filter_map(|o| o["objective"].as_str().map(String::from))
            .collect();
        let lost_text = count_names(&lost_names);
        let assists: Vec<&str> = d["assistedBy"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default();
        let who = if assists.is_empty() {
            killed_by.to_string()
        } else {
            format!("{killed_by} with {}", assists.join(", "))
        };
        let title = if let Some(rep) = repeat {
            let gap = ((d_min - rep["minute"].as_f64().unwrap_or(0.0)) * 60_000.0) as i64;
            format!(
                "Second death to {killed_by} in {}{}",
                clock(gap),
                if lost.is_empty() {
                    String::new()
                } else {
                    format!(", then the enemy took {lost_text}")
                }
            )
        } else {
            format!("Death, then the enemy took {lost_text}")
        };
        let mut detail = format!("Killed by {who} in {}.", d["zone"].as_str().unwrap_or("map"));
        if let Some(rep) = repeat {
            detail.push_str(&format!(
                " You had also died to {killed_by} at {}; the second fight was taken from behind.",
                rep["time"].as_str().unwrap_or("")
            ));
        }
        if let Some(first_lost) = lost.first() {
            detail.push_str(&format!(
                " {} fell at {}.",
                first_lost["objective"].as_str().unwrap_or("objective"),
                first_lost["time"].as_str().unwrap_or("")
            ));
        }
        let score = (if repeat.is_some() { 5.0 } else { 0.0 })
            + (if lost.is_empty() { 0.0 } else { 3.0 + lost.len() as f64 });
        moments.push((
            score,
            json!({
                "minute": round_dec(d_min, 2),
                "time": d["time"],
                "type": if repeat.is_some() { "repeat-death" } else { "death-then-objective" },
                "title": title,
                "detail": detail,
            }),
        ));
    }

    for d in &deaths {
        let sd = d["shutdownGoldGiven"].as_i64().unwrap_or(0);
        if sd >= 300 {
            let d_min = d["minute"].as_f64().unwrap_or(0.0);
            moments.push((
                2.0 + sd as f64 / 300.0,
                json!({
                    "minute": round_dec(d_min, 2),
                    "time": d["time"],
                    "type": "shutdown",
                    "title": format!("Gave a {sd} gold shutdown to {}", d["killedBy"].as_str().unwrap_or("enemy")),
                    "detail": format!("In {}. Dying with a bounty hands the lead back.", d["zone"].as_str().unwrap_or("map")),
                }),
            ));
        }
    }

    // Largest 2-minute team gold swings
    let mut swings: Vec<(usize, usize, i64)> = Vec::new();
    for m in 2..series.len() {
        let delta = series[m]["teamGoldDiff"].as_i64().unwrap_or(0)
            - series[m - 2]["teamGoldDiff"].as_i64().unwrap_or(0);
        swings.push((m - 2, m, delta));
    }
    swings.sort_by(|a, b| b.2.abs().cmp(&a.2.abs()));
    let mut used: Vec<usize> = Vec::new();
    for (from, to, delta) in swings {
        if delta.abs() < 1500 || used.len() >= 3 {
            break;
        }
        if used.iter().any(|&u| u.abs_diff(to) < 3) {
            continue;
        }
        used.push(to);
        let in_win = |min: f64| min >= from as f64 && min <= to as f64;
        let d_cnt = deaths.iter().filter(|e| in_win(e["minute"].as_f64().unwrap_or(-1.0))).count();
        let td_cnt = ka.iter().filter(|e| in_win(e["minute"].as_f64().unwrap_or(-1.0))).count();
        let mut parts = Vec::new();
        if td_cnt > 0 {
            parts.push(format!("you had {td_cnt} takedown{}", if td_cnt > 1 { "s" } else { "" }));
        }
        if d_cnt > 0 {
            parts.push(format!("you died {}", if d_cnt == 1 { "once".to_string() } else { format!("{d_cnt} times") }));
        }
        for team in ["ally", "enemy"] {
            let names: Vec<String> = objectives
                .iter()
                .filter(|o| o["team"].as_str() == Some(team) && in_win(o["minute"].as_f64().unwrap_or(-1.0)))
                .filter_map(|o| o["objective"].as_str().map(String::from))
                .collect();
            if !names.is_empty() {
                parts.push(format!(
                    "{} took {}",
                    if team == "ally" { "your team" } else { "the enemy" },
                    count_names(&names)
                ));
            }
        }
        let detail = if parts.is_empty() {
            "No direct involvement from you in that window.".to_string()
        } else {
            format!("In that window: {}.", parts.join("; "))
        };
        moments.push((
            delta.abs() as f64 / 800.0,
            json!({
                "minute": to as f64,
                "time": format!("{from}:00-{to}:00"),
                "type": if delta > 0 { "swing-for" } else { "swing-against" },
                "title": format!("Team gold swung {}{} in two minutes", if delta > 0 { "+" } else { "" }, delta),
                "detail": detail,
            }),
        ));
    }

    // Multi-kill bursts
    let mut i = 0;
    while i < ka.len() {
        let start_min = ka[i]["minute"].as_f64().unwrap_or(0.0);
        let mut end = i;
        while end < ka.len() && ka[end]["minute"].as_f64().unwrap_or(0.0) - start_min <= 0.5 {
            end += 1;
        }
        let kills_in_burst: Vec<&Value> = ka[i..end]
            .iter()
            .filter(|k| k["type"].as_str() != Some("assist"))
            .collect();
        if kills_in_burst.len() >= 2 {
            let victims: Vec<&str> = kills_in_burst
                .iter()
                .filter_map(|k| k["victim"].as_str())
                .collect();
            moments.push((
                1.5 + kills_in_burst.len() as f64,
                json!({
                    "minute": round_dec(start_min, 2),
                    "time": ka[i]["time"],
                    "type": "good-play",
                    "title": format!("{} kills in {}", kills_in_burst.len(), ka[i]["zone"].as_str().unwrap_or("fight")),
                    "detail": format!("Killed {}.", victims.join(" and ")),
                }),
            ));
            i = end;
        } else {
            i += 1;
        }
    }

    moments.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    moments.truncate(limit);
    moments.sort_by(|a, b| {
        a.1["minute"]
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&b.1["minute"].as_f64().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    moments.into_iter().map(|(_, v)| v).collect()
}

pub fn review_data(
    m: &Value,
    timeline: &Value,
    puuid: &str,
    static_data: &StaticData,
) -> Result<Value, String> {
    let detail = match_detail(m, puuid, static_data)?;
    let tl = analyze_timeline(m, timeline, puuid, static_data)?;
    let series = minute_series(m, timeline, puuid)?;
    let moments = key_moments(&tl, &series, 6);
    Ok(json!({
        "detail": detail,
        "timeline": tl,
        "series": series,
        "keyMoments": moments,
        "mapSize": 14800,
        "ddragonVersion": static_data.version,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_ward_droughts_and_builds_review() {
        let m = json!({
            "metadata": { "matchId": "NA1_999999" },
            "info": {
                "gameCreation": 1700000000000i64,
                "gameDuration": 1800,
                "gameVersion": "16.1.1",
                "queueId": 420,
                "teams": [
                    { "teamId": 100, "win": true, "objectives": { "tower": {"kills": 8}, "dragon": {"kills": 3}, "baron": {"kills": 1} } },
                    { "teamId": 200, "win": false, "objectives": { "tower": {"kills": 2}, "dragon": {"kills": 1}, "baron": {"kills": 0} } }
                ],
                "participants": [
                    {
                        "puuid": "p1", "teamId": 100, "teamPosition": "BOTTOM", "championName": "Lucian",
                        "win": true, "kills": 12, "deaths": 2, "assists": 8, "champLevel": 16,
                        "totalMinionsKilled": 210, "neutralMinionsKilled": 10, "goldEarned": 15000,
                        "totalDamageDealtToChampions": 32000, "totalDamageTaken": 14000,
                        "visionScore": 24, "visionWardsBoughtInGame": 1, "totalTimeSpentDead": 60,
                        "item0": 3508, "summoner1Id": 4, "summoner2Id": 21
                    },
                    {
                        "puuid": "p2", "teamId": 200, "teamPosition": "BOTTOM", "championName": "Vayne",
                        "win": false, "kills": 3, "deaths": 8, "assists": 4, "champLevel": 13,
                        "totalMinionsKilled": 170, "neutralMinionsKilled": 0, "goldEarned": 10000,
                        "totalDamageDealtToChampions": 18000, "totalDamageTaken": 20000,
                        "visionScore": 12, "visionWardsBoughtInGame": 0, "totalTimeSpentDead": 200
                    }
                ]
            }
        });
        let tl = json!({
            "info": {
                "participants": [
                    { "participantId": 1, "puuid": "p1" },
                    { "participantId": 6, "puuid": "p2" }
                ],
                "frames": [
                    {
                        "participantFrames": {
                            "1": { "totalGold": 500, "xp": 0, "level": 1, "minionsKilled": 0, "jungleMinionsKilled": 0, "position": { "x": 1000, "y": 1000 } },
                            "6": { "totalGold": 500, "xp": 0, "level": 1, "minionsKilled": 0, "jungleMinionsKilled": 0, "position": { "x": 14000, "y": 14000 } }
                        },
                        "events": [
                            { "type": "WARD_PLACED", "timestamp": 60000, "creatorId": 1, "wardType": "YELLOW_TRINKET" }
                        ]
                    },
                    {
                        "participantFrames": {
                            "1": { "totalGold": 4500, "xp": 3500, "level": 7, "minionsKilled": 75, "jungleMinionsKilled": 0, "position": { "x": 11000, "y": 2000 } },
                            "6": { "totalGold": 3200, "xp": 2900, "level": 6, "minionsKilled": 60, "jungleMinionsKilled": 0, "position": { "x": 12000, "y": 2200 } }
                        },
                        "events": [
                            { "type": "WARD_PLACED", "timestamp": 420000, "creatorId": 1, "wardType": "CONTROL_WARD" }
                        ]
                    }
                ]
            }
        });
        let rev = review_data(&m, &tl, "p1", &StaticData::default()).unwrap();
        assert_eq!(rev["detail"]["champion"], "Lucian");
        assert_eq!(rev["timeline"]["wards"]["placed"], 2);
        assert_eq!(rev["timeline"]["wards"]["controlPlaced"], 1);
        let droughts = rev["timeline"]["wards"]["droughts"].as_array().unwrap();
        assert_eq!(droughts.len(), 2); // 1:00->7:00 (6m) and 7:00->30:00 (23m)
        assert_eq!(droughts[0]["minutes"], 6.0);
    }
}

