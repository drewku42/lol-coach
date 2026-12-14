// Coaching plan: rank goal, up to 3 active focuses, per-game scorecards, and focus suggestions.
// Reads and writes ~/.config/lol-coach/plan.json in the exact schema shared with the Claude Code plugin.
use crate::analysis::{round_dec, GameRecord};
use crate::config::config_path;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const TIERS: &[&str] = &[
    "IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND", "MASTER",
];
pub const MAX_ACTIVE: usize = 3;

fn is_apex(tier: &str) -> bool {
    matches!(tier, "MASTER" | "GRANDMASTER" | "CHALLENGER")
}

pub fn rank_value(tier: &str, division: Option<&str>, lp: i64) -> Result<i64, String> {
    let t = tier.trim().to_uppercase();
    if is_apex(&t) {
        return Ok(2800 + lp);
    }
    let ti = TIERS
        .iter()
        .position(|&x| x == t)
        .ok_or_else(|| format!("Unknown tier \"{tier}\". Use one of: {}.", TIERS.join(", ")))?;
    let div = division.unwrap_or("IV").trim().to_uppercase();
    let di = match div.as_str() {
        "IV" => 0,
        "III" => 1,
        "II" => 2,
        "I" => 3,
        _ => return Err(format!("Unknown division \"{div}\". Use IV, III, II or I.")),
    };
    Ok((ti as i64) * 400 + di * 100 + lp)
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
    }
}

pub fn rank_label(tier: &str, division: Option<&str>, lp: Option<i64>) -> String {
    let t = tier.trim().to_uppercase();
    if is_apex(&t) {
        format!("{} {} LP", cap(&t), lp.unwrap_or(0))
    } else {
        let div = division.unwrap_or("IV");
        match lp {
            Some(v) => format!("{} {} {} LP", cap(&t), div, v),
            None => format!("{} {}", cap(&t), div),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankSnapshot {
    pub tier: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub division: Option<String>,
    pub lp: i64,
    #[serde(default)]
    pub wins: i64,
    #[serde(default)]
    pub losses: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankGoal {
    pub queue: String,
    pub tier: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub division: Option<String>,
    pub set_at: i64,
    #[serde(default)]
    pub start: Option<RankSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Focus {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub finding: String,
    pub rule: String,
    pub metric: String,
    pub op: String,
    pub threshold: f64,
    pub target_hits: usize,
    pub target_window: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub champion: Option<String>,
    pub status: String,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerPlan {
    #[serde(default)]
    pub goal: Option<RankGoal>,
    #[serde(default)]
    pub focuses: Vec<Focus>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PlanStore {
    #[serde(default)]
    pub players: HashMap<String, PlayerPlan>,
}

pub struct MetricMeta {
    pub label: &'static str,
    pub unit: &'static str,
    pub better: &'static str,
}

pub fn metric_meta(name: &str) -> Option<MetricMeta> {
    Some(match name {
        "early_deaths" => MetricMeta { label: "Deaths before 14:00", unit: "deaths", better: "lower" },
        "mid_deaths" => MetricMeta { label: "Deaths from 14:00 to 25:00", unit: "deaths", better: "lower" },
        "solo_deaths" => MetricMeta { label: "Times solo-killed", unit: "deaths", better: "lower" },
        "deaths" => MetricMeta { label: "Deaths", unit: "deaths", better: "lower" },
        "time_dead_pct" => MetricMeta { label: "Time spent dead", unit: "%", better: "lower" },
        "cs_at_10" => MetricMeta { label: "CS at 10:00", unit: "CS", better: "higher" },
        "cs_per_min" => MetricMeta { label: "CS per minute", unit: "CS/min", better: "higher" },
        "gold_diff_15" => MetricMeta { label: "Gold lead over lane opponent at 15:00", unit: "gold", better: "higher" },
        "control_wards" => MetricMeta { label: "Control wards bought", unit: "wards", better: "higher" },
        "vision_per_min" => MetricMeta { label: "Vision score per minute", unit: "/min", better: "higher" },
        "kill_participation" => MetricMeta { label: "Kill participation", unit: "%", better: "higher" },
        _ => return None,
    })
}

pub fn metric_value(metric: &str, g: &GameRecord) -> Option<f64> {
    match metric {
        "early_deaths" => g.death_events.as_ref().map(|ds| ds.iter().filter(|d| d.phase == "early").count() as f64),
        "mid_deaths" => g.death_events.as_ref().map(|ds| ds.iter().filter(|d| d.phase == "mid").count() as f64),
        "solo_deaths" => g.death_events.as_ref().map(|ds| ds.iter().filter(|d| d.kind == "solo-killed").count() as f64),
        "deaths" => Some(g.deaths as f64),
        "time_dead_pct" => Some(g.time_dead_pct),
        "cs_at_10" => g.cs_at_10,
        "cs_per_min" => Some(g.cs_per_min),
        "gold_diff_15" => g.gold_diff_at_15,
        "control_wards" => Some(g.control_wards as f64),
        "vision_per_min" => Some(g.vision_per_min),
        "kill_participation" => g.kill_participation,
        _ => None,
    }
}

pub fn goal_progress(goal: &RankGoal, current: Option<&RankSnapshot>, recent_games: usize, recent_wins: usize) -> Value {
    let target = rank_value(&goal.tier, goal.division.as_deref(), 0).unwrap_or(0);
    let target_label = rank_label(&goal.tier, goal.division.as_deref(), None);
    let mut out = serde_json::to_value(goal).unwrap_or(json!({}));
    out["target"] = json!(target_label);

    let Some(cur) = current else {
        out["status"] = json!("unranked");
        out["note"] = json!(format!("No rank in {} yet. Finish placements first.", goal.queue));
        return out;
    };

    let now = rank_value(&cur.tier, cur.division.as_deref(), cur.lp).unwrap_or(0);
    let start_snap = goal.start.as_ref().unwrap_or(cur);
    let start = rank_value(&start_snap.tier, start_snap.division.as_deref(), start_snap.lp).unwrap_or(now);
    let lp_to_go = (target - now).max(0);
    let lp_gained = now - start;
    let divisions_to_go = (lp_to_go + 99) / 100;
    let percent = if target <= start {
        if now >= target { 100 } else { 0 }
    } else {
        ((100.0 * (now - start) as f64) / (target - start) as f64)
            .round()
            .clamp(0.0, 100.0) as i64
    };
    let status = if now >= target { "reached" } else { "in progress" };

    out["current"] = json!(rank_label(&cur.tier, cur.division.as_deref(), Some(cur.lp)));
    out["started"] = json!(rank_label(&start_snap.tier, start_snap.division.as_deref(), Some(start_snap.lp)));
    out["lpToGo"] = json!(lp_to_go);
    out["lpGainedSinceSet"] = json!(lp_gained);
    out["divisionsToGo"] = json!(divisions_to_go);
    out["percent"] = json!(percent);
    out["status"] = json!(status);

    if recent_games >= 10 && status != "reached" {
        let wr = recent_wins as f64 / recent_games as f64;
        let recent_wr = (wr * 100.0).round() as i64;
        let per_game = 22.0 * (2.0 * wr - 1.0);
        let est = if per_game > 0.5 {
            Some((lp_to_go as f64 / per_game).ceil() as i64)
        } else {
            None
        };
        out["recentWinRate"] = json!(recent_wr);
        out["estimatedGames"] = json!(est);
        out["paceNote"] = match est {
            Some(g) => json!(format!("About {g} games at your recent {recent_wr}% win rate (rough: assumes ~22 LP per game).")),
            None => json!(format!("At your recent {recent_wr}% win rate your rank will not rise; the focuses are how that changes.")),
        };
    }
    out
}

pub fn scorecard(focus: &Focus, records: &[GameRecord]) -> Value {
    let mut rows: Vec<(i64, Value, bool)> = records
        .iter()
        .filter(|g| {
            !g.remake
                && focus.queue.as_deref().map_or(true, |q| g.queue == q)
                && focus.role.as_deref().map_or(true, |r| g.role.as_deref() == Some(r))
                && focus.champion.as_deref().map_or(true, |c| g.champion.eq_ignore_ascii_case(c))
        })
        .filter_map(|g| {
            let v = round_dec(metric_value(&focus.metric, g)?, 1);
            let pass = if focus.op == ">=" { v >= focus.threshold } else { v <= focus.threshold };
            Some((
                g.start,
                json!({
                    "matchId": g.match_id,
                    "start": g.start,
                    "champion": g.champion,
                    "win": g.win,
                    "value": v,
                    "pass": pass,
                }),
                pass,
            ))
        })
        .collect();

    rows.sort_by_key(|x| x.0);

    let since_all: Vec<&(i64, Value, bool)> = rows.iter().filter(|x| x.0 >= focus.created_at).collect();
    let before_all: Vec<&(i64, Value, bool)> = rows.iter().filter(|x| x.0 < focus.created_at).collect();
    let before_recent: Vec<&(i64, Value, bool)> = before_all
        .iter()
        .rev()
        .take(focus.target_window)
        .copied()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let window: Vec<&(i64, Value, bool)> = since_all
        .iter()
        .rev()
        .take(focus.target_window)
        .copied()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let window_hits = window.iter().filter(|x| x.2).count();

    json!({
        "target": format!("{} of {} games", focus.target_hits, focus.target_window),
        "since": {
            "games": since_all.len(),
            "hits": since_all.iter().filter(|x| x.2).count(),
            "recent": window.iter().map(|x| x.1.clone()).collect::<Vec<_>>(),
        },
        "before": {
            "games": before_recent.len(),
            "hits": before_recent.iter().filter(|x| x.2).count(),
            "recent": before_recent.iter().map(|x| x.1.clone()).collect::<Vec<_>>(),
        },
        "achieved": window.len() >= focus.target_window && window_hits >= focus.target_hits,
        "gamesLeftInWindow": focus.target_window.saturating_sub(window.len()),
    })
}

fn wr_pct(gs: &[&GameRecord]) -> i64 {
    if gs.is_empty() {
        return 0;
    }
    ((100.0 * gs.iter().filter(|g| g.win).count() as f64) / gs.len() as f64).round() as i64
}

pub fn suggest_focuses(records: &[GameRecord]) -> Vec<Value> {
    let games: Vec<&GameRecord> = records.iter().filter(|g| !g.remake).collect();
    if games.len() < 8 {
        return vec![];
    }
    let timed: Vec<&GameRecord> = games.iter().copied().filter(|g| g.death_events.is_some()).collect();
    let mut role_counts: HashMap<&str, usize> = HashMap::new();
    for g in &games {
        if let Some(ref r) = g.role {
            *role_counts.entry(r.as_str()).or_insert(0) += 1;
        }
    }
    let main_role = role_counts
        .into_iter()
        .max_by_key(|x| x.1)
        .map(|x| x.0)
        .unwrap_or("");

    let mut out: Vec<(i64, Value)> = Vec::new();
    fn push_sugg(
        out: &mut Vec<(i64, Value)>,
        impact: f64,
        metric: &str,
        threshold: f64,
        title: &str,
        finding: String,
        rule: &str,
        target_hits: usize,
    ) {
        let op = if metric_meta(metric).map(|m| m.better) == Some("higher") { ">=" } else { "<=" };
        let imp = impact.round() as i64;
        out.push((
            imp,
            json!({
                "impact": imp,
                "op": op,
                "targetHits": target_hits,
                "targetWindow": 10,
                "metric": metric,
                "threshold": threshold,
                "title": title,
                "finding": finding,
                "rule": rule,
            }),
        ));
    }

    if timed.len() >= 8 {
        let bad_early: Vec<&GameRecord> = timed.iter().copied().filter(|g| metric_value("early_deaths", g).unwrap_or(0.0) >= 2.0).collect();
        let ok_early: Vec<&GameRecord> = timed.iter().copied().filter(|g| metric_value("early_deaths", g).unwrap_or(0.0) <= 1.0).collect();
        if bad_early.len() >= 3 && !ok_early.is_empty() && wr_pct(&ok_early) - wr_pct(&bad_early) >= 15 {
            let diff = wr_pct(&ok_early) - wr_pct(&bad_early);
            push_sugg(
                &mut out,
                (bad_early.len() as i64 * diff) as f64,
                "early_deaths",
                1.0,
                "Survive the early game",
                format!("With 0-1 deaths before 14:00 you win {}% ({} games); with 2 or more you win {}% ({} games).", wr_pct(&ok_early), ok_early.len(), wr_pct(&bad_early), bad_early.len()),
                "Before 14:00, do not take a fight unless you can see the enemy jungler on the map.",
                8,
            );
        }

        let bad_mid: Vec<&GameRecord> = timed.iter().copied().filter(|g| metric_value("mid_deaths", g).unwrap_or(0.0) >= 3.0).collect();
        let ok_mid: Vec<&GameRecord> = timed.iter().copied().filter(|g| metric_value("mid_deaths", g).unwrap_or(0.0) <= 1.0).collect();
        if bad_mid.len() >= 3 && ok_mid.len() >= 3 && wr_pct(&ok_mid) - wr_pct(&bad_mid) >= 15 {
            let diff = wr_pct(&ok_mid) - wr_pct(&bad_mid);
            push_sugg(
                &mut out,
                (bad_mid.len() as i64 * diff) as f64 * 0.9,
                "mid_deaths",
                1.0,
                "Stop getting picked in the mid game",
                format!("With 0-1 deaths between 14:00 and 25:00 you win {}% ({} games); with 3 or more you win {}% ({} games).", wr_pct(&ok_mid), ok_mid.len(), wr_pct(&bad_mid), bad_mid.len()),
                "After 14:00, do not walk into river or enemy jungle alone without a ward ahead of you.",
                8,
            );
        }

        let solo_avg: f64 = timed.iter().filter_map(|g| metric_value("solo_deaths", g)).sum::<f64>() / timed.len() as f64;
        if solo_avg >= 1.2 {
            push_sugg(
                &mut out,
                timed.len() as f64 * solo_avg * 4.0,
                "solo_deaths",
                0.0,
                "Stop losing 1v1s",
                format!("You are solo-killed {} times per game on average.", round_dec(solo_avg, 1)),
                "After losing a 1v1 to someone, do not fight them alone again that game.",
                6,
            );
        }
    }

    let ward_avg: f64 = games.iter().map(|g| g.control_wards as f64).sum::<f64>() / games.len() as f64;
    let ward_goal: f64 = match main_role {
        "support" => 3.0,
        "jungle" => 2.0,
        _ => 1.0,
    };
    if ward_avg < ward_goal * 0.6 {
        let none = games.iter().filter(|g| g.control_wards == 0).count();
        push_sugg(
            &mut out,
            none as f64 * 6.0,
            "control_wards",
            ward_goal,
            "Buy control wards",
            format!("You bought no control ward in {} of {} games (average {} per game).", none, games.len(), round_dec(ward_avg, 1)),
            "Buy a control ward on your first two backs after 8:00 and place it before the next objective.",
            8,
        );
    }

    let laners: Vec<&GameRecord> = games
        .iter()
        .copied()
        .filter(|g| matches!(g.role.as_deref(), Some("top" | "mid" | "adc")) && g.cs_at_10.is_some())
        .collect();
    if laners.len() >= 6 {
        let cs10: f64 = laners.iter().filter_map(|g| g.cs_at_10).sum::<f64>() / laners.len() as f64;
        if cs10 < 70.0 {
            let goal = ((cs10 + 8.0) / 5.0).round() * 5.0;
            push_sugg(
                &mut out,
                laners.len() as f64 * (70.0 - cs10) * 0.8,
                "cs_at_10",
                goal,
                "Farm better in lane",
                format!("You average {} CS at 10:00 in lane ({} games); around 80 is strong.", cs10.round() as i64, laners.len()),
                "Last-hit every minion you can reach safely before thinking about trading.",
                7,
            );
        }
    }

    let deaths_avg: f64 = games.iter().map(|g| g.deaths as f64).sum::<f64>() / games.len() as f64;
    let has_death_sugg = out
        .iter()
        .any(|(_, v)| v["metric"].as_str().unwrap_or("").ends_with("deaths"));
    if deaths_avg >= 6.0 && !has_death_sugg {
        push_sugg(
            &mut out,
            games.len() as f64 * (deaths_avg - 5.0) * 5.0,
            "deaths",
            5.0,
            "Die less",
            format!("You average {} deaths per game.", round_dec(deaths_avg, 1)),
            "Before every fight, ask whether you would still take it if you could not get the kill.",
            8,
        );
    }

    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, v)| v).collect()
}

// ---- persistence --------------------------------------------------------------

pub fn plan_path() -> PathBuf {
    if let Ok(p) = std::env::var("LOL_COACH_PLAN") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    config_path()
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("plan.json")
}

fn read_store() -> PlanStore {
    fs::read_to_string(plan_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_store(store: &PlanStore) -> Result<(), String> {
    let path = plan_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(store).map_err(|e| e.to_string())? + "\n";
    fs::write(path, body).map_err(|e| e.to_string())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn load_plan(riot_id: &str) -> PlayerPlan {
    read_store()
        .players
        .get(&riot_id.to_lowercase())
        .cloned()
        .unwrap_or_default()
}

fn save_plan(riot_id: &str, plan: PlayerPlan) -> Result<PlayerPlan, String> {
    let mut store = read_store();
    store.players.insert(riot_id.to_lowercase(), plan.clone());
    write_store(&store)?;
    Ok(plan)
}

pub fn set_goal(
    riot_id: &str,
    tier: &str,
    division: Option<&str>,
    queue: &str,
    current: Option<RankSnapshot>,
) -> Result<RankGoal, String> {
    let t = tier.trim().to_uppercase();
    if !TIERS.contains(&t.as_str()) {
        return Err(format!("Goal tier must be one of: {}.", TIERS.join(", ")));
    }
    if !matches!(queue, "ranked_solo" | "ranked_flex") {
        return Err("Goal queue must be ranked_solo or ranked_flex.".to_string());
    }
    let div = if t == "MASTER" {
        None
    } else {
        Some(division.unwrap_or("IV").trim().to_uppercase())
    };
    let target = rank_value(&t, div.as_deref(), 0)?;
    if let Some(ref cur) = current {
        if rank_value(&cur.tier, cur.division.as_deref(), cur.lp)? >= target {
            return Err(format!(
                "You are already {}, at or above that goal. Pick a higher one.",
                rank_label(&cur.tier, cur.division.as_deref(), Some(cur.lp))
            ));
        }
    }
    let mut plan = load_plan(riot_id);
    let goal = RankGoal {
        queue: queue.to_string(),
        tier: t,
        division: div,
        set_at: now_ms(),
        start: current,
    };
    plan.goal = Some(goal.clone());
    save_plan(riot_id, plan)?;
    Ok(goal)
}

pub fn clear_goal(riot_id: &str) -> Result<(), String> {
    let mut plan = load_plan(riot_id);
    plan.goal = None;
    save_plan(riot_id, plan)?;
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewFocusInput {
    pub title: String,
    #[serde(default)]
    pub finding: String,
    pub rule: String,
    pub metric: String,
    pub op: Option<String>,
    pub threshold: f64,
    pub target_hits: Option<usize>,
    pub target_window: Option<usize>,
    pub queue: Option<String>,
    pub role: Option<String>,
    pub champion: Option<String>,
}

pub fn add_focus(riot_id: &str, input: NewFocusInput) -> Result<Focus, String> {
    let meta = metric_meta(&input.metric).ok_or_else(|| format!("Unknown metric \"{}\".", input.metric))?;
    if !input.threshold.is_finite() {
        return Err("A focus needs a numeric threshold.".to_string());
    }
    if input.title.trim().is_empty() || input.rule.trim().is_empty() {
        return Err("A focus needs a title and a rule to practise.".to_string());
    }
    let mut plan = load_plan(riot_id);
    let active: Vec<&Focus> = plan.focuses.iter().filter(|f| f.status == "active").collect();
    if active.len() >= MAX_ACTIVE {
        return Err(format!("There are already {MAX_ACTIVE} active focuses. Retire one first."));
    }
    if active.iter().any(|f| f.metric == input.metric) {
        return Err(format!("There is already an active focus on {}.", meta.label));
    }
    let now = now_ms();
    let window = input.target_window.unwrap_or(10).clamp(3, 20);
    let default_hits = ((window as f64) * 0.8).ceil() as usize;
    let hits = input.target_hits.unwrap_or(default_hits).clamp(1, window);
    let op = match input.op.as_deref() {
        Some(">=") => ">=".to_string(),
        Some("<=") => "<=".to_string(),
        _ => if meta.better == "higher" { ">=" } else { "<=" }.to_string(),
    };
    let focus = Focus {
        id: format!("f{:x}", now),
        title: input.title.trim().to_string(),
        finding: input.finding,
        rule: input.rule.trim().to_string(),
        metric: input.metric,
        op,
        threshold: input.threshold,
        target_hits: hits,
        target_window: window,
        queue: input.queue.filter(|s| !s.trim().is_empty()),
        role: input.role.filter(|s| !s.trim().is_empty()),
        champion: input.champion.filter(|s| !s.trim().is_empty()),
        status: "active".to_string(),
        created_at: now,
        closed_at: None,
    };
    plan.focuses.push(focus.clone());
    save_plan(riot_id, plan)?;
    Ok(focus)
}

pub fn set_focus_status(riot_id: &str, id: &str, status: &str) -> Result<Focus, String> {
    if !matches!(status, "active" | "achieved" | "dropped") {
        return Err("Status must be active, achieved or dropped.".to_string());
    }
    let mut plan = load_plan(riot_id);
    let active_count = plan.focuses.iter().filter(|f| f.status == "active").count();
    let focus = plan
        .focuses
        .iter_mut()
        .find(|f| f.id == id)
        .ok_or_else(|| format!("No focus with id \"{id}\"."))?;
    if status == "active" && focus.status != "active" && active_count >= MAX_ACTIVE {
        return Err(format!("There are already {MAX_ACTIVE} active focuses."));
    }
    focus.status = status.to_string();
    focus.closed_at = if status == "active" { None } else { Some(now_ms()) };
    let updated = focus.clone();
    save_plan(riot_id, plan)?;
    Ok(updated)
}

pub fn plan_status(
    riot_id: &str,
    ranks: &HashMap<String, RankSnapshot>,
    records: &[GameRecord],
) -> Value {
    let plan = load_plan(riot_id);
    let goal = plan.goal.as_ref().map(|g| {
        let mut in_queue: Vec<&GameRecord> = records
            .iter()
            .filter(|r| !r.remake && r.queue == g.queue)
            .collect();
        in_queue.sort_by(|a, b| b.start.cmp(&a.start));
        in_queue.truncate(20);
        let wins = in_queue.iter().filter(|r| r.win).count();
        goal_progress(g, ranks.get(&g.queue), in_queue.len(), wins)
    });

    let active: Vec<Value> = plan
        .focuses
        .iter()
        .filter(|f| f.status == "active")
        .filter_map(|f| {
            let meta = metric_meta(&f.metric)?;
            let mut v = serde_json::to_value(f).ok()?;
            v["metricLabel"] = json!(meta.label);
            v["unit"] = json!(meta.unit);
            v["targetText"] = json!(format!(
                "{} {} {}, in {} of {} games",
                meta.label,
                if f.op == ">=" { "at least" } else { "at most" },
                f.threshold,
                f.target_hits,
                f.target_window
            ));
            v["scorecard"] = scorecard(f, records);
            Some(v)
        })
        .collect();

    let past: Vec<Value> = plan
        .focuses
        .iter()
        .filter(|f| f.status != "active")
        .map(|f| {
            json!({
                "id": f.id,
                "title": f.title,
                "status": f.status,
                "metric": f.metric,
                "closedAt": f.closed_at,
            })
        })
        .collect();

    let active_metrics: Vec<String> = plan
        .focuses
        .iter()
        .filter(|f| f.status == "active")
        .map(|f| f.metric.clone())
        .collect();
    let suggestions: Vec<Value> = suggest_focuses(records)
        .into_iter()
        .filter(|s| {
            let m = s["metric"].as_str().unwrap_or("");
            !active_metrics.iter().any(|am| am == m)
        })
        .collect();

    json!({
        "riotId": riot_id,
        "goal": goal,
        "activeFocuses": active,
        "pastFocuses": past,
        "openSlots": MAX_ACTIVE.saturating_sub(active.len()),
        "suggestions": suggestions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_math_matches_node_implementation() {
        assert_eq!(rank_value("SILVER", Some("III"), 19).unwrap(), 919);
        assert_eq!(rank_value("GOLD", Some("IV"), 0).unwrap(), 1200);
        assert_eq!(1200 - 919, 281);
        assert_eq!(rank_value("MASTER", None, 120).unwrap(), 2920);
    }

    #[test]
    fn goal_progress_computes_percent_and_pace() {
        let g = RankGoal {
            queue: "ranked_solo".into(),
            tier: "GOLD".into(),
            division: Some("IV".into()),
            set_at: 1000,
            start: Some(RankSnapshot { tier: "SILVER".into(), division: Some("III".into()), lp: 19, wins: 78, losses: 87 }),
        };
        let cur = RankSnapshot { tier: "SILVER".into(), division: Some("II".into()), lp: 5, wins: 82, losses: 87 };
        let res = goal_progress(&g, Some(&cur), 18, 13);
        assert_eq!(res["lpToGo"], 195);
        assert_eq!(res["lpGainedSinceSet"], 86);
        assert_eq!(res["percent"], 31);
        assert_eq!(res["status"], "in progress");
    }
}
