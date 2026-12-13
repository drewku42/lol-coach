pub mod analysis;
pub mod chat;
pub mod config;
pub mod lcu;
pub mod opgg;
pub mod plan;
pub mod review;
pub mod riot;

use crate::analysis::{aggregate_habits, find_player, game_record, lane_opponent, queue_name, round_dec, GameRecord};
use crate::chat::{ChatMessage, ChatStreamEvent};
use crate::config::{load_config, safe_settings_view, save_settings, SafeSettingsView, SettingsUpdate};
use crate::lcu::LcuStatus;
use crate::opgg::OpggClient;
use crate::plan::{add_focus, clear_goal, plan_status, set_focus_status, set_goal, NewFocusInput, RankSnapshot, TIERS};
use crate::review::review_data;
use crate::riot::{ResolvedPlayer, RiotClient};
use futures_util::stream::{self, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Mutex;

pub struct AppState {
    pub riot: RiotClient,
    pub opgg: OpggClient,
    pub lcu: Arc<Mutex<LcuStatus>>,
    pub active_chat: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            riot: RiotClient::new(),
            opgg: OpggClient::new(),
            lcu: Arc::new(Mutex::new(LcuStatus::default())),
            active_chat: Arc::new(Mutex::new(None)),
        }
    }
}

async fn load_ranks(client: &RiotClient, p: &ResolvedPlayer) -> Result<HashMap<String, RankSnapshot>, String> {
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
                && prefix.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                && !num.is_empty()
                && num.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

// ---- Tauri IPC commands -------------------------------------------------------

#[tauri::command]
fn get_settings() -> SafeSettingsView {
    safe_settings_view()
}

#[tauri::command]
fn update_settings(update: SettingsUpdate) -> Result<SafeSettingsView, String> {
    save_settings(update)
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
    Ok(json!({
        "version": s.version,
        "riotId": if cfg.riot_id.is_empty() { Value::Null } else { json!(cfg.riot_id) },
        "platform": cfg.platform,
        "icons": s.icons,
    }))
}

#[tauri::command]
async fn get_overview(state: State<'_, AppState>, role: Option<String>, queue: Option<String>) -> Result<Value, String> {
    let p = state.riot.resolve_player(None, None).await?;
    let (ranks_res, records_res) = tokio::join!(
        load_ranks(&state.riot, &p),
        load_records(&state.riot, &p, 30)
    );
    let ranks = ranks_res?;
    let (records, requested, partial) = records_res?;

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

fn spawn_lcu_watcher(app: AppHandle, riot: RiotClient, lcu_state: Arc<Mutex<LcuStatus>>) {
    tauri::async_runtime::spawn(async move {
        let mut last_phase = String::new();
        let mut last_connected = false;
        loop {
            let status = lcu::poll_status().await;
            let changed = status.connected != last_connected || status.phase != last_phase;
            let just_finished = matches!(last_phase.as_str(), "InProgress" | "Reconnect")
                && matches!(
                    status.phase.as_str(),
                    "WaitingForStats" | "PreEndOfGame" | "EndOfGame" | "Lobby" | "None"
                );

            if changed {
                *lcu_state.lock().await = status.clone();
                let _ = app.emit("lcu-status", &status);
            }

            if just_finished {
                // Give Riot Match-v5 a few seconds to index the finished match.
                tokio::time::sleep(Duration::from_secs(6)).await;
                let _ = app.emit("match-finished", json!({ "phase": status.phase }));
                if load_config().auto_notify {
                    if let Ok(p) = riot.resolve_player(None, None).await {
                        if let Ok((records, _, _)) = load_records(&riot, &p, 5).await {
                            if let Some(latest) = records.first() {
                                let res = if latest.win { "Victory" } else { "Defeat" };
                                let body = format!(
                                    "{res} on {} ({}) · {:.1} CS/m · {} control wards",
                                    latest.champion,
                                    latest.kda,
                                    latest.cs_per_min,
                                    latest.control_wards
                                );
                                let _ = app
                                    .notification()
                                    .builder()
                                    .title("lol-coach — Match Ready")
                                    .body(body)
                                    .show();
                            }
                        }
                    }
                }
            }

            last_connected = status.connected;
            last_phase = status.phase;
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::default();
    let watcher_riot = state.riot.clone();
    let watcher_lcu = state.lcu.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .setup(move |app| {
            // Native system tray icon & menu
            let show_i = MenuItem::with_id(app, "show", "Open lol-coach", true, None::<&str>)?;
            let refresh_i = MenuItem::with_id(app, "refresh", "Refresh Matches", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit lol-coach", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &refresh_i, &quit_i])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("lol-coach")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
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

            spawn_lcu_watcher(app.handle().clone(), watcher_riot, watcher_lcu);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if load_config().minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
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
            get_live_game,
            set_rank_goal,
            clear_rank_goal,
            create_focus,
            update_focus_status,
            send_chat,
            stop_chat,
        ])
        .run(tauri::generate_context!())
        .expect("error while running lol-coach desktop app");
}
