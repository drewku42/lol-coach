pub mod analysis;
pub mod chat;
pub mod config;
pub mod draft;
pub mod lcu;
pub mod live_client;
pub mod opgg;
pub mod plan;
pub mod review;
pub mod riot;

use crate::analysis::{
    aggregate_habits, find_player, game_record, lane_opponent, queue_name, round_dec, GameRecord,
};
use crate::chat::{ChatMessage, ChatStreamEvent};
use crate::config::{load_config, safe_settings_view, save_settings, SafeSettingsView, SettingsUpdate};
use crate::draft::{candidate_pool_for_role, norm_champ, CandidateMatchupSignal, DraftInput};
use crate::lcu::LcuStatus;
use crate::live_client::LiveHudSnapshot;
use crate::opgg::OpggClient;
use crate::plan::{
    add_focus, clear_goal, load_plan, plan_status, set_focus_status, set_goal, NewFocusInput,
    RankSnapshot, TIERS,
};
use crate::review::review_data;
use crate::riot::{ChampionMastery, ResolvedPlayer, RiotClient, StaticData};
use futures_util::stream::{self, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::Mutex;

pub struct AppState {
    pub riot: RiotClient,
    pub opgg: OpggClient,
    pub lcu: Arc<Mutex<LcuStatus>>,
    pub active_chat: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
    pub cached_records: Arc<Mutex<Vec<GameRecord>>>,
    pub cached_masteries: Arc<Mutex<Vec<ChampionMastery>>>,
    pub overlay_click_through: Arc<Mutex<bool>>,
    pub overlay_mock: Arc<Mutex<bool>>,
    pub overlay_mock_scenario: Arc<Mutex<String>>,
    pub latest_hud: Arc<Mutex<Option<LiveHudSnapshot>>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            riot: RiotClient::new(),
            opgg: OpggClient::new(),
            lcu: Arc::new(Mutex::new(LcuStatus::default())),
            active_chat: Arc::new(Mutex::new(None)),
            cached_records: Arc::new(Mutex::new(Vec::new())),
            cached_masteries: Arc::new(Mutex::new(Vec::new())),
            overlay_click_through: Arc::new(Mutex::new(true)),
            overlay_mock: Arc::new(Mutex::new(false)),
            overlay_mock_scenario: Arc::new(Mutex::new("ahead".to_string())),
            latest_hud: Arc::new(Mutex::new(None)),
        }
    }
}

async fn load_ranks(
    client: &RiotClient,
    p: &ResolvedPlayer,
) -> Result<HashMap<String, RankSnapshot>, String> {
    let entries = client.league_entries(p).await?;
    let mut map = HashMap::new();
    for l in entries {
        let q = match l["queueType"].as_str().unwrap_or("") {
            "RANKED_SOLO_5x5" => "ranked_solo",
            "RANKED_FLEX_SR" => "ranked_flex",
            _ => continue,
        };
        let tier = l["tier"].as_str().unwrap_or("").to_string();
        let division = l["rank"].as_str().map(String::from);
        let lp = l["leaguePoints"].as_i64().unwrap_or(0);
        let wins = l["wins"].as_i64().unwrap_or(0);
        let losses = l["losses"].as_i64().unwrap_or(0);
        map.insert(
            q.to_string(),
            RankSnapshot {
                tier,
                division,
                lp,
                wins,
                losses,
            },
        );
    }
    Ok(map)
}

async fn load_records(
    client: &RiotClient,
    p: &ResolvedPlayer,
    count: usize,
) -> Result<(Vec<GameRecord>, usize, bool), String> {
    let ids = client.match_ids(p, 0, count, None).await?;
    let requested = ids.len();
    let deadline = Instant::now() + Duration::from_secs(85);
    let region = p.region.clone();
    let puuid = p.puuid.clone();

    let results: Vec<Option<GameRecord>> = stream::iter(ids.into_iter().map(|id| {
        let client = client.clone();
        let region = region.clone();
        let puuid = puuid.clone();
        async move {
            if Instant::now() >= deadline {
                return None;
            }
            let m = client.get_match_normalized(&id, Some(&region)).await.ok()?;
            let is_classic = m["info"]["gameMode"].as_str() == Some("CLASSIC");
            let tl = if is_classic {
                client.timeline(&id, Some(&region)).await.ok()
            } else {
                None
            };
            game_record(&m, &puuid, tl.as_ref()).ok()
        }
    }))
    .buffer_unordered(4)
    .collect()
    .await;

    let mut records: Vec<GameRecord> = results.into_iter().flatten().collect();
    records.sort_by(|a, b| b.start.cmp(&a.start));
    let partial = records.len() < requested;
    Ok((records, requested, partial))
}

fn game_row(g: &GameRecord) -> Value {
    let early = g
        .death_events
        .as_ref()
        .map(|ds| ds.iter().filter(|d| d.phase == "early").count());
    let mid = g
        .death_events
        .as_ref()
        .map(|ds| ds.iter().filter(|d| d.phase == "mid").count());
    json!({
        "matchId": g.match_id,
        "start": g.start,
        "queue": g.queue,
        "remake": g.remake,
        "win": g.win,
        "champion": g.champion,
        "role": g.role,
        "vs": g.vs,
        "kda": g.kda,
        "minutes": round_dec(g.minutes, 1),
        "deaths": g.deaths,
        "earlyDeaths": early,
        "midDeaths": mid,
        "csPerMin": round_dec(g.cs_per_min, 1),
        "csAt10": g.cs_at_10,
        "goldDiffAt15": g.gold_diff_at_15,
        "visionPerMin": round_dec(g.vision_per_min, 2),
        "controlWards": g.control_wards,
        "killParticipation": g.kill_participation.map(|v| round_dec(v, 0)),
        "damageShare": g.damage_share.map(|v| round_dec(v, 0)),
    })
}

fn valid_match_id(id: &str) -> bool {
    let mut parts = id.split('_');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(prefix), Some(num), None) => {
            !prefix.is_empty()
                && prefix
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                && !num.is_empty()
                && num.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

fn champ_name_by_id(static_data: &StaticData, id: i64) -> Option<String> {
    if id <= 0 {
        return None;
    }
    static_data.champions.get(&id.to_string()).cloned()
}

static OVERLAY_POSITIONED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn position_overlay_top_center(app: &AppHandle) {
    let Some(w) = app.get_webview_window("overlay") else {
        return;
    };
    let monitor = w
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(mon) = monitor else {
        return;
    };
    let scale = mon.scale_factor();
    let expected_w = (1240.0 * scale).round() as i32;
    let win_w = w
        .outer_size()
        .map(|s| s.width as i32)
        .ok()
        .filter(|&width| width >= 200)
        .unwrap_or(expected_w);
    let mon_pos = mon.position();
    let mon_w = mon.size().width as i32;
    let x = mon_pos.x + ((mon_w - win_w) / 2).max(0);
    let y = mon_pos.y + (8.0 * scale).round() as i32;
    let _ = w.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
}

const OVERLAY_LAYOUTS: &[&str] = &["pill", "ghost", "wings"];

fn next_overlay_layout(current: &str) -> &'static str {
    let idx = OVERLAY_LAYOUTS
        .iter()
        .position(|&l| l.eq_ignore_ascii_case(current))
        .unwrap_or(0);
    OVERLAY_LAYOUTS[(idx + 1) % OVERLAY_LAYOUTS.len()]
}

fn cycle_overlay_layout_inner(app: &AppHandle, click_through: bool) -> String {
    let cur = load_config().overlay_layout;
    let next = next_overlay_layout(&cur).to_string();
    let _ = save_settings(SettingsUpdate {
        api_key: None,
        clear_api_key: None,
        riot_id: None,
        platform: None,
        anthropic_api_key: None,
        clear_anthropic_key: None,
        chat_mode: None,
        minimize_to_tray: None,
        auto_notify: None,
        lcu_path: None,
        flash_key: None,
        overlay_enabled: None,
        overlay_auto_show: None,
        overlay_opacity: None,
        overlay_layout: Some(next.clone()),
    });
    let cfg = load_config();
    let visible = app
        .get_webview_window("overlay")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let _ = app.emit(
        "overlay-mode",
        json!({
            "visible": visible,
            "clickThrough": click_through,
            "opacity": cfg.overlay_opacity,
            "layout": cfg.overlay_layout,
            "switched": true,
        }),
    );
    cfg.overlay_layout
}

fn apply_overlay_visibility(app: &AppHandle, visible: bool, click_through: bool) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.set_ignore_cursor_events(click_through);
        if visible {
            let _ = w.show();
            if !OVERLAY_POSITIONED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                position_overlay_top_center(app);
            }
        } else {
            let _ = w.hide();
        }
        let cfg = load_config();
        let _ = app.emit(
            "overlay-mode",
            json!({
                "visible": visible,
                "clickThrough": click_through,
                "opacity": cfg.overlay_opacity,
                "layout": cfg.overlay_layout,
            }),
        );
    }
}

// ---- Tauri IPC commands -------------------------------------------------------

#[tauri::command]
fn get_settings() -> SafeSettingsView {
    safe_settings_view()
}

#[tauri::command]
async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    update: SettingsUpdate,
) -> Result<SafeSettingsView, String> {
    let layout_changed = update.overlay_layout.is_some();
    let saved = save_settings(update)?;
    let visible = app
        .get_webview_window("overlay")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let click_through = *state.overlay_click_through.lock().await;
    let _ = app.emit(
        "overlay-mode",
        json!({
            "visible": visible,
            "clickThrough": click_through,
            "opacity": saved.overlay_opacity,
            "layout": saved.overlay_layout,
            "switched": layout_changed,
        }),
    );
    Ok(saved)
}

#[tauri::command]
async fn test_connection(state: State<'_, AppState>) -> Result<Value, String> {
    Ok(state.riot.verify_connection().await)
}

#[tauri::command]
async fn get_lcu_status(state: State<'_, AppState>) -> Result<LcuStatus, String> {
    let status = lcu::poll_status().await;
    *state.lcu.lock().await = status.clone();
    Ok(status)
}

#[tauri::command]
async fn detect_lcu_account(state: State<'_, AppState>) -> Result<LcuStatus, String> {
    let status = lcu::poll_status().await;
    *state.lcu.lock().await = status.clone();
    if !status.connected {
        return Err("League Client is not running (no lockfile found). Launch League or enter your Riot ID manually.".to_string());
    }
    Ok(status)
}

#[tauri::command]
async fn get_static_data(state: State<'_, AppState>) -> Result<Value, String> {
    let s = state.riot.static_data().await;
    let cfg = load_config();
    let mut champ_list: Vec<String> = s.icons.champion.keys().cloned().collect();
    champ_list.sort();
    Ok(json!({
        "version": s.version,
        "riotId": if cfg.riot_id.is_empty() { Value::Null } else { json!(cfg.riot_id) },
        "platform": cfg.platform,
        "icons": s.icons,
        "championList": champ_list,
    }))
}

#[tauri::command]
async fn get_overview(
    state: State<'_, AppState>,
    role: Option<String>,
    queue: Option<String>,
) -> Result<Value, String> {
    let p = state.riot.resolve_player(None, None).await?;
    let (ranks_res, records_res) = tokio::join!(
        load_ranks(&state.riot, &p),
        load_records(&state.riot, &p, 30)
    );
    let ranks = ranks_res?;
    let (records, requested, partial) = records_res?;

    *state.cached_records.lock().await = records.clone();

    let mut plan_val = plan_status(&p.riot_id, &ranks, &records);
    if partial {
        plan_val["partial"] = json!(format!(
            "Loaded {} of {} recent games (rate-limit budget); refresh to load the rest.",
            records.len(),
            requested
        ));
    }

    let role_filter = role
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(|s| s.to_lowercase());
    let queue_filter = queue
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(|s| s.to_lowercase());

    let filtered: Vec<GameRecord> = records
        .iter()
        .filter(|g| {
            role_filter
                .as_deref()
                .map_or(true, |r| g.role.as_deref() == Some(r))
                && queue_filter.as_deref().map_or(true, |q| g.queue == q)
        })
        .cloned()
        .collect();

    let games: Vec<Value> = filtered.iter().map(game_row).collect();
    let habits = aggregate_habits(&filtered);
    let all_habits = aggregate_habits(&records);

    Ok(json!({
        "riotId": p.riot_id,
        "platform": p.platform,
        "ranks": ranks,
        "plan": plan_val,
        "tiers": TIERS,
        "habits": habits,
        "allHabits": all_habits,
        "games": games,
        "totalGames": records.len(),
    }))
}

#[tauri::command]
async fn get_review(state: State<'_, AppState>, match_id: String) -> Result<Value, String> {
    if !valid_match_id(&match_id) {
        return Err("Bad match id.".to_string());
    }
    let p = state.riot.resolve_player(None, None).await?;
    let (m_res, tl_res, static_data) = tokio::join!(
        state.riot.get_match_normalized(&match_id, None),
        state.riot.timeline(&match_id, None),
        state.riot.static_data()
    );
    let m = m_res?;
    let tl = tl_res?;
    review_data(&m, &tl, &p.puuid, &static_data)
}

#[tauri::command]
async fn get_matchup(state: State<'_, AppState>, match_id: String) -> Result<Value, String> {
    if !valid_match_id(&match_id) {
        return Err("Bad match id.".to_string());
    }
    let p = state.riot.resolve_player(None, None).await?;
    let m = state.riot.get_match_normalized(&match_id, None).await?;
    let me = find_player(&m, &p.puuid)?;
    let opp = lane_opponent(&m, me);
    let pos = match me["teamPosition"].as_str().unwrap_or("") {
        "TOP" => Some("top"),
        "JUNGLE" => Some("jungle"),
        "MIDDLE" => Some("mid"),
        "BOTTOM" => Some("adc"),
        "UTILITY" => Some("support"),
        _ => None,
    };
    let (Some(opp), Some(pos)) = (opp, pos) else {
        return Ok(json!({ "available": false, "reason": "No lane opponent in this game mode." }));
    };
    let my_champ = me["championName"].as_str().unwrap_or("");
    let opp_champ = opp["championName"].as_str().unwrap_or("");
    match state.opgg.matchup(my_champ, opp_champ, pos).await {
        Ok(mut val) => {
            if let Some(obj) = val.as_object_mut() {
                obj.insert("available".into(), json!(true));
            }
            Ok(val)
        }
        Err(err) => Ok(json!({
            "available": false,
            "reason": format!("OP.GG is unavailable right now ({err}).")
        })),
    }
}

#[tauri::command]
async fn get_champ_select(state: State<'_, AppState>) -> Result<Value, String> {
    let static_data = state.riot.static_data().await;
    let Some(sess) = lcu::get_champ_select_session().await? else {
        return Ok(json!({ "active": false }));
    };

    let map_slot = |s: &lcu::ChampSelectSlot| {
        let cid = if s.champion_id > 0 { s.champion_id } else { s.champion_intent_id };
        json!({
            "cellId": s.cell_id,
            "championId": cid,
            "champion": champ_name_by_id(&static_data, cid),
            "locked": s.champion_id > 0,
            "role": s.assigned_position,
            "isLocal": s.is_local,
        })
    };

    let my_team: Vec<Value> = sess.my_team.iter().map(map_slot).collect();
    let their_team: Vec<Value> = sess.their_team.iter().map(map_slot).collect();
    let map_bans = |ids: &[i64]| -> Vec<String> {
        ids.iter()
            .filter_map(|&id| champ_name_by_id(&static_data, id))
            .collect()
    };
    let my_team_bans = map_bans(&sess.my_team_bans);
    let their_team_bans = map_bans(&sess.their_team_bans);
    let bans = map_bans(&sess.bans);
    let my_champion = champ_name_by_id(&static_data, sess.my_champion_id);
    let enemy_laner = sess
        .their_team
        .iter()
        .find(|s| !sess.my_role.is_empty() && s.assigned_position == sess.my_role && s.champion_id > 0)
        .and_then(|s| champ_name_by_id(&static_data, s.champion_id));

    Ok(json!({
        "active": true,
        "myRole": sess.my_role,
        "myChampion": my_champion,
        "enemyLaner": enemy_laner,
        "myTeam": my_team,
        "theirTeam": their_team,
        "bans": bans,
        "myTeamBans": my_team_bans,
        "theirTeamBans": their_team_bans,
    }))
}

#[tauri::command]
async fn analyze_draft_cmd(state: State<'_, AppState>, input: DraftInput) -> Result<Value, String> {
    let records = state.cached_records.lock().await.clone();
    let cfg = load_config();
    let active_focuses: Vec<Value> = if !cfg.riot_id.is_empty() {
        load_plan(&cfg.riot_id)
            .focuses
            .into_iter()
            .filter(|f| f.status == "active")
            .filter_map(|f| serde_json::to_value(f).ok())
            .collect()
    } else {
        vec![]
    };

    // Warm Champion Mastery v4 pool (cached 12h locally; graceful fallback if no Riot API key yet)
    let mut masteries = state.cached_masteries.lock().await.clone();
    if masteries.is_empty() {
        if let Ok(p) = state.riot.resolve_player(None, None).await {
            if let Ok(m) = state.riot.champion_masteries(&p, 25).await {
                *state.cached_masteries.lock().await = m.clone();
                masteries = m;
            }
        }
    }

    // Fetch OP.GG matchup (if both champs known) or general champion build (if only my_champion known)
    let my_c = input
        .my_champion
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let opp_c = input
        .enemy_laner
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let role = input.my_role.trim().to_lowercase();

    let candidates = candidate_pool_for_role(&input, &records, &masteries, 5);

    // Parallel OP.GG pairwise matchup fetches for the top 5 candidate picks when enemy laner is known
    let mut candidate_signals: HashMap<String, CandidateMatchupSignal> = HashMap::new();
    if let Some(opp) = opp_c {
        let fetched: Vec<(String, Option<Value>)> = stream::iter(candidates.iter().cloned().map(|c| {
            let opgg = state.opgg.clone();
            let role_c = role.clone();
            let opp_s = opp.to_string();
            async move {
                let res = opgg.matchup(&c, &opp_s, &role_c).await.ok();
                (c, res)
            }
        }))
        .buffer_unordered(5)
        .collect()
        .await;

        for (champ, maybe_mu) in fetched {
            if let Some(mu) = maybe_mu {
                let wr = mu["headToHead"]["winRate"].as_f64();
                let games = mu["headToHead"]["games"].as_i64().unwrap_or(0);
                let adv = mu["laneAdvantage"].as_str().map(String::from);
                candidate_signals.insert(
                    norm_champ(&champ),
                    CandidateMatchupSignal {
                        head_to_head_wr: wr,
                        head_to_head_games: games,
                        lane_advantage: adv,
                    },
                );
            }
        }
    }

    let build_champ = my_c.or_else(|| candidates.first().map(String::as_str));
    let opgg_data = match (build_champ, opp_c) {
        (Some(me), Some(opp)) => match state.opgg.matchup(me, opp, &role).await {
            Ok(v) => Some(v),
            Err(_) => state.opgg.champion_build(me, &role, "emerald_plus").await.ok(),
        },
        (Some(me), None) => state.opgg.champion_build(me, &role, "emerald_plus").await.ok(),
        _ => None,
    };

    let mut result = draft::analyze_draft(
        &input,
        &records,
        &masteries,
        opgg_data.as_ref(),
        &candidate_signals,
        &active_focuses,
    );
    if let Some(opgg) = opgg_data {
        result["opgg"] = opgg;
    }
    Ok(result)
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRunesRequest {
    pub champion: String,
    pub primary_tree_id: Option<i64>,
    pub secondary_tree_id: Option<i64>,
    pub primary_tree: Option<String>,
    pub secondary_tree: Option<String>,
    pub primary_ids: Option<Vec<i64>>,
    pub secondary_ids: Option<Vec<i64>>,
    pub stat_mod_ids: Option<Vec<i64>>,
    pub keystone: Option<String>,
    pub primary: Option<Vec<String>>,
    pub secondary: Option<Vec<String>>,
}

#[tauri::command]
async fn import_runes_cmd(
    state: State<'_, AppState>,
    req: ImportRunesRequest,
) -> Result<Value, String> {
    let static_data = state.riot.static_data().await;
    let lookup_rune = |name: &str| -> Option<i64> {
        static_data.rune_ids.get(&name.trim().to_lowercase()).copied()
    };

    let primary_style = req
        .primary_tree_id
        .or_else(|| req.primary_tree.as_deref().and_then(&lookup_rune))
        .ok_or_else(|| "Could not resolve primary rune tree ID.".to_string())?;
    let sub_style = req
        .secondary_tree_id
        .or_else(|| req.secondary_tree.as_deref().and_then(&lookup_rune))
        .ok_or_else(|| "Could not resolve secondary rune tree ID.".to_string())?;

    let mut perks: Vec<i64> = Vec::new();
    if let Some(ids) = req.primary_ids.filter(|v| v.len() >= 4) {
        perks.extend(ids.into_iter().take(4));
    } else {
        if let Some(ks) = req.keystone.as_deref().and_then(&lookup_rune) {
            perks.push(ks);
        }
        if let Some(names) = req.primary {
            for n in names {
                if let Some(id) = lookup_rune(&n) {
                    perks.push(id);
                }
            }
        }
    }

    if let Some(ids) = req.secondary_ids.filter(|v| v.len() >= 2) {
        perks.extend(ids.into_iter().take(2));
    } else if let Some(names) = req.secondary {
        for n in names {
            if let Some(id) = lookup_rune(&n) {
                perks.push(id);
            }
        }
    }

    // Default stat shards: Attack Speed (5005), Adaptive Force (5008), Health Scaling (5001)
    let shards = req
        .stat_mod_ids
        .filter(|v| v.len() == 3)
        .unwrap_or_else(|| vec![5005, 5008, 5001]);
    perks.extend(shards);

    let page_name = format!("Tact: {}", req.champion);
    let msg = lcu::import_runes(&page_name, primary_style, sub_style, &perks).await?;
    Ok(json!({ "ok": true, "message": msg }))
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSpellsRequest {
    pub spell_ids: Option<Vec<i64>>,
    pub spell_names: Option<Vec<String>>,
}

#[tauri::command]
async fn import_spells_cmd(
    state: State<'_, AppState>,
    req: ImportSpellsRequest,
) -> Result<Value, String> {
    let static_data = state.riot.static_data().await;
    let cfg = load_config();

    let mut ids: Vec<i64> = if let Some(raw) = req.spell_ids.filter(|v| v.len() >= 2) {
        raw.into_iter().take(2).collect()
    } else if let Some(names) = req.spell_names {
        names
            .iter()
            .filter_map(|n| static_data.spell_ids.get(&n.trim().to_lowercase()).copied())
            .take(2)
            .collect()
    } else {
        vec![]
    };

    if ids.len() < 2 {
        return Err("Need 2 summoner spells to import.".to_string());
    }

    // Respect user's Flash on D (spell1) vs Flash on F (spell2) preference (Flash = ID 4).
    let flash_on_d = cfg.flash_key.eq_ignore_ascii_case("D");
    if ids[0] == 4 && !flash_on_d {
        ids.swap(0, 1);
    } else if ids[1] == 4 && flash_on_d {
        ids.swap(0, 1);
    }

    let msg = lcu::import_summoner_spells(ids[0], ids[1]).await?;
    Ok(json!({ "ok": true, "message": msg, "flashKey": cfg.flash_key }))
}

#[tauri::command]
async fn get_overlay_state(app: AppHandle, state: State<'_, AppState>) -> Result<Value, String> {
    let visible = app
        .get_webview_window("overlay")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let click_through = *state.overlay_click_through.lock().await;
    let is_mock = *state.overlay_mock.lock().await;
    let scenario = state.overlay_mock_scenario.lock().await.clone();
    let hud = if is_mock {
        Some(live_client::mock_snapshot(&scenario))
    } else {
        state.latest_hud.lock().await.clone()
    };
    let cfg = load_config();
    Ok(json!({
        "visible": visible,
        "clickThrough": click_through,
        "opacity": cfg.overlay_opacity,
        "layout": cfg.overlay_layout,
        "isDev": cfg!(debug_assertions),
        "isMock": is_mock,
        "mockScenario": scenario,
        "hud": hud,
    }))
}

#[tauri::command]
async fn set_overlay_visible(
    app: AppHandle,
    state: State<'_, AppState>,
    visible: bool,
    mock: Option<bool>,
    scenario: Option<String>,
) -> Result<Value, String> {
    if let Some(m) = mock {
        *state.overlay_mock.lock().await = m;
    }
    if let Some(sc) = scenario {
        *state.overlay_mock_scenario.lock().await = sc;
    }
    let is_mock = *state.overlay_mock.lock().await;
    let active_scenario = state.overlay_mock_scenario.lock().await.clone();
    // When opening in preview/mock mode, unlock click-through so the user can immediately drag it.
    let click_through = if visible && is_mock {
        *state.overlay_click_through.lock().await = false;
        false
    } else {
        *state.overlay_click_through.lock().await
    };
    apply_overlay_visibility(&app, visible, click_through);
    if visible && is_mock {
        let _ = app.emit("live-hud", live_client::mock_snapshot(&active_scenario));
    }
    Ok(json!({
        "visible": visible,
        "clickThrough": click_through,
        "isMock": is_mock,
        "mockScenario": active_scenario,
    }))
}

#[tauri::command]
async fn toggle_overlay_click_through(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let mut ct = state.overlay_click_through.lock().await;
    *ct = !*ct;
    let click_through = *ct;
    drop(ct);
    let visible = app
        .get_webview_window("overlay")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    apply_overlay_visibility(&app, visible, click_through);
    Ok(json!({ "visible": visible, "clickThrough": click_through }))
}

#[tauri::command]
async fn reset_overlay_position(app: AppHandle) -> Result<Value, String> {
    position_overlay_top_center(&app);
    Ok(json!({ "ok": true }))
}

#[tauri::command]
async fn cycle_overlay_layout(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let click_through = *state.overlay_click_through.lock().await;
    let layout = cycle_overlay_layout_inner(&app, click_through);
    Ok(json!({ "layout": layout }))
}

#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<Value, String> {
    let current = app.package_info().version.to_string();
    let updater = app
        .updater()
        .map_err(|e| format!("Updater unavailable: {e}"))?;
    match updater.check().await {
        Ok(Some(upd)) => Ok(json!({
            "available": true,
            "currentVersion": current,
            "version": upd.version,
            "notes": upd.body.unwrap_or_default(),
        })),
        Ok(None) => Ok(json!({
            "available": false,
            "currentVersion": current,
        })),
        Err(e) => Err(format!("Could not check for updates: {e}")),
    }
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<Value, String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Updater unavailable: {e}"))?;
    let Some(upd) = updater
        .check()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?
    else {
        return Ok(json!({ "installed": false, "message": "Already up to date." }));
    };
    upd.download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Update installation failed: {e}"))?;
    app.restart();
}

#[tauri::command]
async fn get_live_game(state: State<'_, AppState>) -> Result<Value, String> {
    let p = state.riot.resolve_player(None, None).await?;
    let (game_res, static_data) = tokio::join!(state.riot.live_game(&p), state.riot.static_data());
    let Some(game) = game_res? else {
        return Ok(json!({ "riotId": p.riot_id, "inGame": false }));
    };
    let participants = game["participants"].as_array().cloned().unwrap_or_default();
    let side = |team_id: i64| -> Vec<Value> {
        participants
            .iter()
            .filter(|x| x["teamId"].as_i64() == Some(team_id))
            .map(|x| {
                let cid = x["championId"].as_i64().unwrap_or(0).to_string();
                let cname = static_data
                    .champions
                    .get(&cid)
                    .cloned()
                    .unwrap_or_else(|| format!("champion {cid}"));
                json!({
                    "champion": cname,
                    "riotId": x["riotId"],
                    "isPlayer": x["puuid"].as_str() == Some(p.puuid.as_str()),
                })
            })
            .collect()
    };
    let secs = game["gameLength"].as_i64().unwrap_or(0).max(0);
    Ok(json!({
        "riotId": p.riot_id,
        "inGame": true,
        "queue": queue_name(game["gameQueueConfigId"].as_i64().unwrap_or(0)),
        "gameMode": game["gameMode"],
        "minutesElapsed": secs / 60,
        "blueTeam": side(100),
        "redTeam": side(200),
    }))
}

#[tauri::command]
async fn set_rank_goal(
    state: State<'_, AppState>,
    tier: String,
    division: Option<String>,
    queue: Option<String>,
) -> Result<Value, String> {
    let p = state.riot.resolve_player(None, None).await?;
    let q = queue.unwrap_or_else(|| "ranked_solo".to_string());
    let ranks = load_ranks(&state.riot, &p).await?;
    let goal = set_goal(&p.riot_id, &tier, division.as_deref(), &q, ranks.get(&q).cloned())?;
    serde_json::to_value(goal).map_err(|e| e.to_string())
}

#[tauri::command]
async fn clear_rank_goal(state: State<'_, AppState>) -> Result<Value, String> {
    let p = state.riot.resolve_player(None, None).await?;
    clear_goal(&p.riot_id)?;
    Ok(json!({ "cleared": true }))
}

#[tauri::command]
async fn create_focus(state: State<'_, AppState>, focus: NewFocusInput) -> Result<Value, String> {
    let p = state.riot.resolve_player(None, None).await?;
    let created = add_focus(&p.riot_id, focus)?;
    serde_json::to_value(created).map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_focus_status(
    state: State<'_, AppState>,
    id: String,
    status: String,
) -> Result<Value, String> {
    let p = state.riot.resolve_player(None, None).await?;
    let updated = set_focus_status(&p.riot_id, &id, &status)?;
    serde_json::to_value(updated).map_err(|e| e.to_string())
}

#[tauri::command]
async fn send_chat(
    app: AppHandle,
    state: State<'_, AppState>,
    message: String,
    session_id: Option<String>,
    context: Option<String>,
    history: Option<Vec<ChatMessage>>,
) -> Result<(), String> {
    if message.trim().is_empty() {
        return Err("Say something first.".to_string());
    }
    {
        let mut active = state.active_chat.lock().await;
        if let Some(handle) = active.take() {
            handle.abort();
        }
    }
    let ctx = context.unwrap_or_default();
    let hist = history.unwrap_or_default();
    let app_clone = app.clone();
    let handle = tokio::spawn(async move {
        chat::run_chat(message, session_id, ctx, hist, move |ev: ChatStreamEvent| {
            let _ = app_clone.emit("chat-event", ev);
        })
        .await;
    });
    *state.active_chat.lock().await = Some(handle);
    Ok(())
}

#[tauri::command]
async fn stop_chat(state: State<'_, AppState>) -> Result<(), String> {
    let mut active = state.active_chat.lock().await;
    if let Some(handle) = active.take() {
        handle.abort();
    }
    Ok(())
}

fn spawn_background_watchers(
    app: AppHandle,
    riot: RiotClient,
    lcu_state: Arc<Mutex<LcuStatus>>,
    overlay_ct: Arc<Mutex<bool>>,
    overlay_mock: Arc<Mutex<bool>>,
    latest_hud: Arc<Mutex<Option<LiveHudSnapshot>>>,
) {
    // 1. LCU phase + Champ Select + Post-game notification watcher
    let app_lcu = app.clone();
    let riot_lcu = riot.clone();
    let ct_lcu = overlay_ct.clone();
    let mock_lcu = overlay_mock.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_phase = String::new();
        let mut last_connected = false;
        let mut last_cs_fingerprint = String::new();
        loop {
            let status = lcu::poll_status().await;
            let changed = status.connected != last_connected || status.phase != last_phase;
            let just_finished = matches!(last_phase.as_str(), "InProgress" | "Reconnect")
                && matches!(
                    status.phase.as_str(),
                    "WaitingForStats" | "PreEndOfGame" | "EndOfGame" | "Lobby" | "None"
                );
            let entered_champ_select = status.phase == "ChampSelect" && last_phase != "ChampSelect";

            if changed {
                *lcu_state.lock().await = status.clone();
                let _ = app_lcu.emit("lcu-status", &status);
            }

            if entered_champ_select {
                last_cs_fingerprint.clear();
                let _ = app_lcu.emit("champ-select-entered", ());
            }

            if status.phase == "ChampSelect" {
                if let Ok(Some(sess)) = lcu::get_champ_select_session().await {
                    let fp = serde_json::to_string(&sess).unwrap_or_default();
                    if fp != last_cs_fingerprint {
                        last_cs_fingerprint = fp;
                        let _ = app_lcu.emit("champ-select-updated", ());
                    }
                }
            } else if !last_cs_fingerprint.is_empty() {
                last_cs_fingerprint.clear();
            }

            if just_finished {
                // Auto-hide real overlay when game ends (unless user is explicitly previewing mock)
                if !*mock_lcu.lock().await {
                    apply_overlay_visibility(&app_lcu, false, *ct_lcu.lock().await);
                }
                tokio::time::sleep(Duration::from_secs(6)).await;
                let _ = app_lcu.emit("match-finished", json!({ "phase": status.phase }));
                if load_config().auto_notify {
                    if let Ok(p) = riot_lcu.resolve_player(None, None).await {
                        if let Ok((records, _, _)) = load_records(&riot_lcu, &p, 5).await {
                            if let Some(latest) = records.first() {
                                let res = if latest.win { "Victory" } else { "Defeat" };
                                let body = format!(
                                    "{res} on {} ({}) · {:.1} CS/m · {} control wards",
                                    latest.champion,
                                    latest.kda,
                                    latest.cs_per_min,
                                    latest.control_wards
                                );
                                let _ = app_lcu
                                    .notification()
                                    .builder()
                                    .title("Tact — Match Ready")
                                    .body(body)
                                    .show();
                            }
                        }
                    }
                }
            }

            last_connected = status.connected;
            last_phase = status.phase.clone();
            let sleep_secs = if status.phase == "ChampSelect" { 2 } else { 4 };
            tokio::time::sleep(Duration::from_secs(sleep_secs)).await;
        }
    });

    // 2. Live Client Data API (127.0.0.1:2999) watcher powering the single-monitor HUD overlay
    tauri::async_runtime::spawn(async move {
        let mut was_live = false;
        loop {
            let is_mock = *overlay_mock.lock().await;
            if !is_mock {
                let cfg = load_config();
                let focuses = if !cfg.riot_id.is_empty() {
                    load_plan(&cfg.riot_id).focuses
                } else {
                    vec![]
                };
                let static_data = riot.static_data().await;
                match live_client::poll_live_game(&static_data, &focuses).await {
                    Some(snap) => {
                        *latest_hud.lock().await = Some(snap.clone());
                        let _ = app.emit("live-hud", &snap);
                        if !was_live && cfg.overlay_enabled && cfg.overlay_auto_show {
                            *overlay_ct.lock().await = true;
                            apply_overlay_visibility(&app, true, true);
                        }
                        was_live = true;
                    }
                    None => {
                        if was_live {
                            *latest_hud.lock().await = None;
                            let _ = app.emit("live-hud", Value::Null);
                            apply_overlay_visibility(&app, false, *overlay_ct.lock().await);
                            was_live = false;
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

#[cfg(debug_assertions)]
fn spawn_dev_ui_reloader(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let ui_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui");
        let overlay_files = ["overlay.html", "overlay.css", "overlay.js", "prototypes.js"];
        let main_files = ["index.html", "style.css", "app.js", "draft_view.js"];
        let snapshot = |files: &[&str]| -> Vec<Option<std::time::SystemTime>> {
            files
                .iter()
                .map(|f| std::fs::metadata(ui_dir.join(f)).and_then(|m| m.modified()).ok())
                .collect()
        };
        let mut last_ov = snapshot(&overlay_files);
        let mut last_main = snapshot(&main_files);
        loop {
            tokio::time::sleep(Duration::from_millis(600)).await;
            let cur_ov = snapshot(&overlay_files);
            if cur_ov != last_ov {
                last_ov = cur_ov;
                if let Some(w) = app.get_webview_window("overlay") {
                    let _ = w.eval("window.location.reload()");
                }
            }
            let cur_main = snapshot(&main_files);
            if cur_main != last_main {
                last_main = cur_main;
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.eval("window.location.reload()");
                }
            }
        }
    });
}

fn register_overlay_shortcuts(app: &AppHandle, overlay_ct: Arc<Mutex<bool>>) {
    let app_h = app.clone();
    let ct_h = overlay_ct.clone();
    let _ = app.global_shortcut().on_shortcut("CmdOrControl+Shift+H", move |_app, _sc, ev| {
        if ev.state == ShortcutState::Pressed {
            if let Some(w) = app_h.get_webview_window("overlay") {
                let next = !w.is_visible().unwrap_or(false);
                let ct = ct_h.try_lock().map(|g| *g).unwrap_or(true);
                apply_overlay_visibility(&app_h, next, ct);
            }
        }
    });

    let app_o = app.clone();
    let ct_o = overlay_ct.clone();
    let _ = app.global_shortcut().on_shortcut("CmdOrControl+Shift+O", move |_app, _sc, ev| {
        if ev.state == ShortcutState::Pressed {
            if let Ok(mut guard) = ct_o.try_lock() {
                *guard = !*guard;
                let ct = *guard;
                drop(guard);
                let visible = app_o
                    .get_webview_window("overlay")
                    .and_then(|w| w.is_visible().ok())
                    .unwrap_or(false);
                apply_overlay_visibility(&app_o, visible, ct);
            }
        }
    });

    // Cycle live HUD prototypes mid-game: Pill Bar -> Ghost Minimal -> Split Wings
    let app_p = app.clone();
    let ct_p = overlay_ct;
    let _ = app.global_shortcut().on_shortcut("CmdOrControl+Shift+P", move |_app, _sc, ev| {
        if ev.state == ShortcutState::Pressed {
            let ct = ct_p.try_lock().map(|g| *g).unwrap_or(true);
            let _ = cycle_overlay_layout_inner(&app_p, ct);
        }
    });

    // Dev-only instant overlay UI reload without restarting Tact or recompiling Rust
    #[cfg(debug_assertions)]
    {
        let app_r = app.clone();
        let _ = app.global_shortcut().on_shortcut("CmdOrControl+Shift+R", move |_app, _sc, ev| {
            if ev.state == ShortcutState::Pressed {
                if let Some(w) = app_r.get_webview_window("overlay") {
                    let _ = w.eval("window.location.reload()");
                }
            }
        });
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::default();
    let watcher_riot = state.riot.clone();
    let watcher_lcu = state.lcu.clone();
    let watcher_ct = state.overlay_click_through.clone();
    let watcher_mock = state.overlay_mock.clone();
    let watcher_hud = state.latest_hud.clone();
    let tray_ct = state.overlay_click_through.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(state)
        .setup(move |app| {
            let show_i = MenuItem::with_id(app, "show", "Open Tact", true, None::<&str>)?;
            let overlay_i = MenuItem::with_id(
                app,
                "toggle_overlay",
                "Toggle In-Game Overlay (Ctrl+Shift+H)",
                true,
                None::<&str>,
            )?;
            let refresh_i = MenuItem::with_id(app, "refresh", "Refresh Matches", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Tact", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &overlay_i, &refresh_i, &quit_i])?;

            let ct_for_tray = tray_ct.clone();
            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Tact")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "toggle_overlay" => {
                        if let Some(w) = app.get_webview_window("overlay") {
                            let next = !w.is_visible().unwrap_or(false);
                            let ct = ct_for_tray.try_lock().map(|g| *g).unwrap_or(true);
                            apply_overlay_visibility(app, next, ct);
                        }
                    }
                    "refresh" => {
                        let _ = app.emit("app-refresh", ());
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app);

            position_overlay_top_center(app.handle());
            register_overlay_shortcuts(app.handle(), watcher_ct.clone());
            #[cfg(debug_assertions)]
            spawn_dev_ui_reloader(app.handle().clone());
            spawn_background_watchers(
                app.handle().clone(),
                watcher_riot,
                watcher_lcu,
                watcher_ct,
                watcher_mock,
                watcher_hud,
            );
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    if load_config().minimize_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            test_connection,
            get_lcu_status,
            detect_lcu_account,
            get_static_data,
            get_overview,
            get_review,
            get_matchup,
            get_champ_select,
            analyze_draft_cmd,
            import_runes_cmd,
            import_spells_cmd,
            get_overlay_state,
            set_overlay_visible,
            toggle_overlay_click_through,
            reset_overlay_position,
            cycle_overlay_layout,
            check_for_update,
            install_update,
            get_live_game,
            set_rank_goal,
            clear_rank_goal,
            create_focus,
            update_focus_status,
            send_chat,
            stop_chat,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tact desktop app");
}
