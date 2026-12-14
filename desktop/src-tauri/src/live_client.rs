// Tact — Official Riot Live Client Data API (https://127.0.0.1:2999/liveclientdata/allgamedata)
// 100% ToS-compliant, local-only, zero Riot API calls, zero memory reading.
// Powers the single-monitor transparent HUD overlay, Live Game-State Build Adapter, and timing cues.
use crate::analysis::{clock, round_dec};
use crate::draft::{norm_champ, traits_of, BuildArchetype, DamageType};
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
pub struct LiveNextBuy {
    pub priority: String, // "high" | "medium"
    pub tag: String,      // e.g. "ANTI-HEAL", "ARMOR PEN", "SURVIVAL", "MAGIC RESIST"
    pub item: String,
    pub cost: i64,
    pub can_afford: bool,
    pub reason: String,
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
    #[serde(default)]
    pub item_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveObjectives {
    pub ally_dragons: i64,
    pub enemy_dragons: i64,
    pub ally_grubs: i64,
    pub enemy_grubs: i64,
    pub ally_barons: i64,
    pub enemy_barons: i64,
    pub ally_towers: i64,
    pub enemy_towers: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soul_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveTempo {
    pub label: String,
    pub favorable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveHudSnapshot {
    pub active: bool,
    pub is_mock: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mock_scenario: Option<String>,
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
    pub my_completed_items: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opp_completed_items: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_spike_label: Option<String>,
    pub kill_streak: i64,
    pub shutdown_gold: i64,
    pub objectives: LiveObjectives,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo: Option<LiveTempo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub man_advantage: Option<String>,
    pub next_buy: Option<LiveNextBuy>,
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

fn is_armor_item(id: i64) -> bool {
    matches!(
        id,
        3047 | // Plated Steelcaps
        3075 | // Thornmail
        3076 | // Bramble Vest
        3082 | // Warden's Mail
        3110 | // Frozen Heart
        3143 | // Randuin's Omen
        3068 | // Sunfire Aegis
        6662 | // Iceborn Gauntlet
        6665 | // Jak'Sho
        3742 | // Dead Man's Plate
        2502 | // Unending Despair
        3026 | // Guardian Angel
        3157 | // Zhonya's Hourglass
        6333   // Death's Dance
    )
}

fn has_any(ids: &[i64], targets: &[i64]) -> bool {
    ids.iter().any(|id| targets.contains(id))
}

/// Live Game-State Build Adapter: inspects *who is actually fed* and *what enemies actually bought*,
/// while suppressing reminders for items already present in the player's own inventory.
fn compute_live_next_buy(
    game_time: f64,
    my_champ: &str,
    my_role: &str,
    current_gold: i64,
    my_item_ids: &[i64],
    enemies: &[LivePlayerGold],
) -> Option<LiveNextBuy> {
    if game_time < 300.0 || enemies.is_empty() {
        return None;
    }

    let my_t = traits_of(my_champ);
    let is_adc = my_role == "adc";

    let owns_anti_heal = has_any(my_item_ids, &[3123, 3033, 3916, 3165, 3076, 3075, 6609]);
    let owns_armor_pen = has_any(my_item_ids, &[3036, 3033, 3035, 3302, 6694, 3071]);
    let owns_mr = has_any(my_item_ids, &[3155, 3156, 3091, 3102, 3111, 2504, 4401, 3302]);
    let owns_qss = has_any(my_item_ids, &[3140, 3139]);
    let owns_anti_dive = has_any(my_item_ids, &[3026, 3157, 3072, 3047]);

    let avg_enemy_gold = enemies.iter().map(|e| e.item_gold).sum::<i64>() / (enemies.len().max(1) as i64);

    // 1. Scan live enemy states
    let mut fed_healer: Option<&LivePlayerGold> = None;
    let mut fed_ap: Option<&LivePlayerGold> = None;
    let mut fed_ad_diver: Option<&LivePlayerGold> = None;
    let mut enemy_armor_items = 0usize;
    let mut armor_stacker: Option<&LivePlayerGold> = None;
    let mut pick_cc_threat: Option<&LivePlayerGold> = None;

    for e in enemies {
        let t = traits_of(&e.champion);
        let is_fed = e.kills >= 4 || (e.kills >= 3 && e.deaths <= 2) || (e.item_gold - avg_enemy_gold >= 1200 && game_time >= 600.0);
        let armor_ct = e.item_ids.iter().filter(|&&id| is_armor_item(id)).count();
        enemy_armor_items += armor_ct;
        if armor_ct >= 2 && armor_stacker.is_none() {
            armor_stacker = Some(e);
        }

        if t.healing && (is_fed || enemies.iter().filter(|x| traits_of(&x.champion).healing).count() >= 2) {
            if fed_healer.map(|cur| e.kills > cur.kills).unwrap_or(true) {
                fed_healer = Some(e);
            }
        }
        if t.dmg == DamageType::Ap && is_fed {
            if fed_ap.map(|cur| e.kills > cur.kills).unwrap_or(true) {
                fed_ap = Some(e);
            }
        }
        if t.dive && t.dmg != DamageType::Ap && is_fed {
            if fed_ad_diver.map(|cur| e.kills > cur.kills).unwrap_or(true) {
                fed_ad_diver = Some(e);
            }
        }
        if matches!(
            norm_champ(&e.champion).as_str(),
            "malzahar" | "lissandra" | "amumu" | "leona" | "ashe" | "morgana" | "twistedfate"
        ) {
            pick_cc_threat = Some(e);
        }
    }

    // Priority A: Combined Enemy Armor-Stacking + Fed Healer (Crit/Lethality → Mortal Reminder in 1 slot!)
    if enemy_armor_items >= 2 && fed_healer.is_some() && !owns_armor_pen && my_t.dmg != DamageType::Ap {
        let healer = fed_healer.unwrap();
        let (item, cost) = if owns_anti_heal {
            ("Finish Mortal Reminder", 2500)
        } else {
            ("Executioner's (800g) → Mortal Reminder", 800)
        };
        return Some(LiveNextBuy {
            priority: "high".into(),
            tag: "LIVE PIVOT".into(),
            item: item.into(),
            cost,
            can_afford: current_gold >= cost,
            reason: format!(
                "{} armor items live + {} ({}/{}) sustain — Mortal solves both in one slot.",
                enemy_armor_items, healer.champion, healer.kills, healer.deaths
            ),
        });
    }

    // Priority B: Enemies actually stacking armor in live inventory (>= 2 armor items, >= 11m)
    if enemy_armor_items >= 2 && game_time >= 660.0 && !owns_armor_pen && my_t.dmg != DamageType::Ap {
        let (item, cost) = match my_t.archetype {
            BuildArchetype::OnHitAdc => ("Terminus", 3000),
            BuildArchetype::LethalityAd => ("Serylda's Grudge", 3000),
            BuildArchetype::AdBruiser => ("Black Cleaver", 3000),
            _ => ("Last Whisper (1450g) → LDR", 1450),
        };
        let who = armor_stacker
            .map(|e| format!("{} is stacking armor", e.champion))
            .unwrap_or_else(|| format!("Enemy team built {enemy_armor_items} armor items"));
        return Some(LiveNextBuy {
            priority: "high".into(),
            tag: "ARMOR PEN".into(),
            item: item.into(),
            cost,
            can_afford: current_gold >= cost,
            reason: format!("{who} — prioritize % armor pen before 4th item."),
        });
    }

    // Priority C: Fed enemy healer and you don't own anti-heal yet
    if let Some(healer) = fed_healer {
        if !owns_anti_heal && game_time >= 480.0 {
            let (item, cost) = match my_t.archetype {
                BuildArchetype::ApCarry | BuildArchetype::Enchanter => ("Oblivion Orb", 800),
                BuildArchetype::Tank => ("Bramble Vest", 800),
                _ => ("Executioner's Calling", 800),
            };
            return Some(LiveNextBuy {
                priority: "high".into(),
                tag: "ANTI-HEAL".into(),
                item: item.into(),
                cost,
                can_afford: current_gold >= cost,
                reason: format!(
                    "{} is {}/{} — 800g Grievous Wounds pays for itself in the very next fight.",
                    healer.champion, healer.kills, healer.deaths
                ),
            });
        }
    }

    // Priority D: Fed AD Assassin / Diver threatening ADC
    if let Some(diver) = fed_ad_diver {
        if is_adc && !owns_anti_dive && game_time >= 720.0 {
            let (item, cost) = match my_t.archetype {
                BuildArchetype::OnHitAdc => ("Seeker's / Zhonya's or GA", 1600),
                _ => ("Guardian Angel / Plated Steelcaps", 1200),
            };
            return Some(LiveNextBuy {
                priority: "high".into(),
                tag: "ANTI-DIVE".into(),
                item: item.into(),
                cost,
                can_afford: current_gold >= cost,
                reason: format!(
                    "{} is {}/{} ({}g items) — hold mobility and add an armor/revive buffer.",
                    diver.champion, diver.kills, diver.deaths, diver.item_gold
                ),
            });
        }
    }

    // Priority E: Fed AP Carry and you don't own MR yet
    if let Some(ap) = fed_ap {
        if !owns_mr && game_time >= 720.0 {
            let (item, cost) = match my_t.archetype {
                BuildArchetype::OnHitAdc => ("Negatron (850g) → Wit's End", 850),
                BuildArchetype::ApCarry => ("Verdant Barrier → Banshee's", 1600),
                _ => ("Hexdrinker (1300g) → Maw", 1300),
            };
            return Some(LiveNextBuy {
                priority: "medium".into(),
                tag: "MAGIC RESIST".into(),
                item: item.into(),
                cost,
                can_afford: current_gold >= cost,
                reason: format!(
                    "{} is {}/{} — a single MR component stops AP burst one-shots.",
                    ap.champion, ap.kills, ap.deaths
                ),
            });
        }
    }

    // Priority F: Mid-game suppression/pick CC threat for ADC
    if let Some(cc) = pick_cc_threat {
        if is_adc && !owns_qss && game_time >= 960.0 {
            return Some(LiveNextBuy {
                priority: "medium".into(),
                tag: "CC SURVIVAL".into(),
                item: "Quicksilver Sash (1300g)".into(),
                cost: 1300,
                can_afford: current_gold >= 1300,
                reason: format!(
                    "{} pick CC can end objective fights — sit on QSS after 2 core items.",
                    cc.champion
                ),
            });
        }
    }

    None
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

    let item_value_of = |p: &Value| -> (i64, Vec<i64>, i64) {
        let mut ids = Vec::new();
        let mut completed = 0i64;
        let total = p["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|it| {
                        let id_num = it["itemID"].as_i64().unwrap_or(0);
                        if id_num > 0 {
                            ids.push(id_num);
                        }
                        let id = id_num.to_string();
                        let price = it["price"].as_i64().unwrap_or(0);
                        let count = it["count"].as_i64().unwrap_or(1).max(1);
                        let unit = static_data.item_gold.get(&id).copied().unwrap_or(price);
                        if unit >= 2200 {
                            completed += count;
                        }
                        unit * count
                    })
                    .sum()
            })
            .unwrap_or(0);
        (total, ids, completed)
    };

    let mut allies = Vec::new();
    let mut enemies = Vec::new();
    let mut ally_names: Vec<String> = Vec::new();
    let mut enemy_names: Vec<String> = Vec::new();
    let mut ally_gold = 0i64;
    let mut enemy_gold = 0i64;
    let mut my_item_gold = 0i64;
    let mut my_completed_items = 0i64;
    let mut my_item_ids: Vec<i64> = Vec::new();
    let mut lane_opp_gold: Option<i64> = None;
    let mut lane_opp_name: Option<String> = None;
    let mut opp_completed_items: Option<i64> = None;
    let mut alive_allies = 0usize;
    let mut alive_enemies = 0usize;
    let mut min_enemy_respawn: Option<f64> = None;
    let mut min_ally_respawn: Option<f64> = None;
    let mut control_ward_stack = 0i64;

    for p in players {
        let team = p["team"].as_str().unwrap_or("");
        let pos = norm_pos(p["position"].as_str().unwrap_or("")).to_string();
        let champ = p["championName"].as_str().unwrap_or("?").to_string();
        let is_dead = p["isDead"].as_bool().unwrap_or(false);
        let respawn = p["respawnTimer"].as_f64().unwrap_or(0.0);
        let (ig, ids, completed) = item_value_of(p);
        let sc = &p["scores"];
        let is_me = std::ptr::eq(p, me_row);
        let p_names: Vec<String> = [
            p["riotIdGameName"].as_str(),
            p["summonerName"].as_str(),
            p["riotId"].as_str(),
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect();

        if is_me {
            my_item_gold = ig;
            my_completed_items = completed;
            my_item_ids = ids.clone();
            if let Some(items) = p["items"].as_array() {
                for it in items {
                    if it["itemID"].as_i64() == Some(2055) {
                        control_ward_stack += it["count"].as_i64().unwrap_or(1).max(1);
                    }
                }
            }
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
            item_ids: ids,
        };
        if team == my_team {
            ally_gold += ig;
            ally_names.extend(p_names);
            if !is_dead {
                alive_allies += 1;
            } else if respawn >= 4.0 {
                min_ally_respawn = Some(match min_ally_respawn {
                    Some(cur) => cur.min(respawn),
                    None => respawn,
                });
            }
            allies.push(row);
        } else {
            enemy_gold += ig;
            enemy_names.extend(p_names);
            if !is_dead {
                alive_enemies += 1;
            } else if respawn >= 4.0 {
                min_enemy_respawn = Some(match min_enemy_respawn {
                    Some(cur) => cur.min(respawn),
                    None => respawn,
                });
            }
            if !my_role.is_empty() && pos == my_role {
                lane_opp_gold = Some(ig);
                lane_opp_name = Some(champ);
                opp_completed_items = Some(completed);
            }
            enemies.push(row);
        }
    }

    let tempo = if enemies.len() >= 2 && alive_allies > alive_enemies {
        min_enemy_respawn.map(|sec| LiveTempo {
            label: format!("{alive_allies}v{alive_enemies} · {}s", sec.round() as i64),
            favorable: true,
        })
    } else if allies.len() >= 2 && alive_enemies > alive_allies {
        min_ally_respawn.map(|sec| LiveTempo {
            label: format!("{alive_allies}v{alive_enemies} · {}s", sec.round() as i64),
            favorable: false,
        })
    } else {
        None
    };
    let man_advantage = tempo.as_ref().filter(|t| t.favorable).map(|t| t.label.clone());

    let item_spike_label = opp_completed_items.and_then(|opp| {
        if my_completed_items > 0 || opp > 0 {
            Some(format!("{my_completed_items}v{opp}"))
        } else {
            None
        }
    });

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

    let has_control_ward = control_ward_stack > 0 || my_item_ids.contains(&2055);
    let has_farsight = my_item_ids.contains(&3363);
    let has_yellow_trinket = my_item_ids.contains(&3340);

    let lane_gold_diff = lane_opp_gold.map(|og| (my_item_gold + current_gold) - og);
    let team_gold_diff = ally_gold - enemy_gold;

    // Scan live match events for exact early/mid deaths, unbroken kill streak, and objective counts.
    let mut ev_early_deaths = 0i64;
    let mut ev_mid_deaths = 0i64;
    let mut has_kill_events = false;
    let mut kill_streak = 0i64;
    let mut objectives = LiveObjectives::default();

    let me_summoner = me_row["summonerName"].as_str().unwrap_or("");
    let me_game_name = me_row["riotIdGameName"].as_str().unwrap_or(my_name);
    let is_me_name = |name: &str| -> bool {
        !name.is_empty()
            && ((!me_game_name.is_empty() && name.eq_ignore_ascii_case(me_game_name))
                || (!me_summoner.is_empty() && name.eq_ignore_ascii_case(me_summoner))
                || (!my_riot_id.is_empty() && name.eq_ignore_ascii_case(my_riot_id)))
    };
    let is_ally_killer = |name: &str| -> Option<bool> {
        let lower = name.trim().to_lowercase();
        if lower.is_empty() {
            return None;
        }
        if ally_names.iter().any(|n| n == &lower) {
            Some(true)
        } else if enemy_names.iter().any(|n| n == &lower) {
            Some(false)
        } else {
            None
        }
    };

    if let Some(evs) = data["events"]["Events"].as_array() {
        for ev in evs {
            let kind = ev["EventName"].as_str().unwrap_or("");
            match kind {
                "ChampionKill" => {
                    has_kill_events = true;
                    let killer = ev["KillerName"].as_str().unwrap_or("");
                    let victim = ev["VictimName"].as_str().unwrap_or("");
                    if is_me_name(killer) {
                        kill_streak += 1;
                    }
                    if is_me_name(victim) {
                        kill_streak = 0;
                        let t = ev["EventTime"].as_f64().unwrap_or(0.0);
                        if t <= 840.0 {
                            ev_early_deaths += 1;
                        } else if t <= 1500.0 {
                            ev_mid_deaths += 1;
                        }
                    }
                }
                "DragonKill" => {
                    if let Some(ally) = is_ally_killer(ev["KillerName"].as_str().unwrap_or("")) {
                        if ally {
                            objectives.ally_dragons += 1;
                        } else {
                            objectives.enemy_dragons += 1;
                        }
                    }
                }
                "HordeKill" => {
                    if let Some(ally) = is_ally_killer(ev["KillerName"].as_str().unwrap_or("")) {
                        if ally {
                            objectives.ally_grubs += 1;
                        } else {
                            objectives.enemy_grubs += 1;
                        }
                    }
                }
                "BaronKill" => {
                    if let Some(ally) = is_ally_killer(ev["KillerName"].as_str().unwrap_or("")) {
                        if ally {
                            objectives.ally_barons += 1;
                        } else {
                            objectives.enemy_barons += 1;
                        }
                    }
                }
                "TurretKilled" => {
                    let turret = ev["TurretKilled"].as_str().unwrap_or("");
                    if let Some(ally) = is_ally_killer(ev["KillerName"].as_str().unwrap_or("")) {
                        if ally {
                            objectives.ally_towers += 1;
                        } else {
                            objectives.enemy_towers += 1;
                        }
                    } else if turret.contains("_T1_") {
                        // Blue (ORDER) turret destroyed by CHAOS
                        if my_team == "CHAOS" {
                            objectives.ally_towers += 1;
                        } else {
                            objectives.enemy_towers += 1;
                        }
                    } else if turret.contains("_T2_") {
                        // Red (CHAOS) turret destroyed by ORDER
                        if my_team == "ORDER" {
                            objectives.ally_towers += 1;
                        } else {
                            objectives.enemy_towers += 1;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    objectives.soul_status = if objectives.ally_dragons >= 4 {
        Some("ALLY SOUL".into())
    } else if objectives.enemy_dragons >= 4 {
        Some("ENEMY SOUL".into())
    } else if objectives.ally_dragons == 3 {
        Some("SOUL PT".into())
    } else if objectives.enemy_dragons == 3 {
        Some("ENEMY SOUL PT".into())
    } else {
        None
    };

    let shutdown_gold = match kill_streak {
        0..=2 => 0,
        3 => 450,
        4 => 600,
        5 => 700,
        6 => 800,
        _ => 1000,
    };

    let early_deaths_live = if has_kill_events || game_time > 840.0 {
        if has_kill_events { ev_early_deaths } else { deaths }
    } else {
        deaths
    };
    let mid_deaths_live = if has_kill_events { ev_mid_deaths } else { deaths };

    // Live focus tracking (keep user's adopted focuses visible throughout the match!)
    let mut focuses = Vec::new();
    for f in active_focuses.iter().filter(|x| x.status == "active") {
        let cur = match f.metric.as_str() {
            "deaths" => Some(deaths as f64),
            "early_deaths" => Some(early_deaths_live as f64),
            "mid_deaths" if game_time > 840.0 => Some(mid_deaths_live as f64),
            "cs_per_min" => Some(cs_per_min),
            "cs_at_10" if game_time <= 660.0 => Some(cs as f64),
            "gold_diff_15" => lane_gold_diff.map(|g| g as f64),
            "vision_per_min" => Some(round_dec(ward_score / mins, 2)),
            "control_wards" => Some(control_ward_stack as f64),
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

    let next_buy = compute_live_next_buy(
        game_time,
        &my_champ,
        &my_role,
        current_gold,
        &my_item_ids,
        &enemies,
    );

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
        mock_scenario: None,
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
        my_completed_items,
        opp_completed_items,
        item_spike_label,
        kill_streak,
        shutdown_gold,
        objectives,
        tempo,
        man_advantage,
        next_buy,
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
            body: "Past 14:00 & Lv 9 — swap Yellow Trinket to Blue so you never face-check dark river bushes.".into(),
        });
    }

    if current_gold >= 1350 && game_time >= 300.0 {
        out.push(EarpieceNudge {
            severity: "info".into(),
            title: format!("Recall window ({}g in bag)", current_gold),
            body: "Crash the next wave and spend gold before contesting river or dragon.".into(),
        });
    }

    if game_time >= 840.0 && game_time <= 1500.0 && lane_gold_diff.unwrap_or(0) >= 800 && kills >= 3 && deaths <= 2 {
        out.push(EarpieceNudge {
            severity: "good".into(),
            title: "Protect your lead".into(),
            body: "You're ahead with a bounty — shove mid wave first, rotate with support, avoid solo sidelane face-checks.".into(),
        });
    }

    if game_time >= 600.0 && role != "support" && cs_per_min > 0.0 && cs_per_min < 6.0 {
        out.push(EarpieceNudge {
            severity: "warn".into(),
            title: "CS pace slipping".into(),
            body: format!("Currently {cs_per_min:.1} CS/m — catch mid waves cleanly between skirmishes."),
        });
    }

    if game_time >= 1500.0 && deaths >= 4 {
        out.push(EarpieceNudge {
            severity: "warn".into(),
            title: "Late-game death timers".into(),
            body: "One pick loses Baron or game — stay behind frontline and wait for key enemy CC.".into(),
        });
    }

    out.truncate(2);
    out
}

/// Generates realistic mock HUD snapshots for instant single-monitor testing without launching League.
pub fn mock_snapshot(scenario: &str) -> LiveHudSnapshot {
    match scenario {
        "tanks" => {
            let enemies = vec![
                LivePlayerGold {
                    champion: "Ornn".into(),
                    position: "top".into(),
                    is_me: false,
                    item_gold: 6400,
                    kills: 2,
                    deaths: 1,
                    assists: 6,
                    cs: 158,
                    item_ids: vec![3047, 3068, 3075], // Steelcaps + Sunfire + Thornmail
                },
                LivePlayerGold {
                    champion: "Amumu".into(),
                    position: "jungle".into(),
                    is_me: false,
                    item_gold: 5600,
                    kills: 3,
                    deaths: 2,
                    assists: 8,
                    cs: 122,
                    item_ids: vec![3047, 3110], // Steelcaps + Frozen Heart
                },
                LivePlayerGold {
                    champion: "Soraka".into(),
                    position: "support".into(),
                    is_me: false,
                    item_gold: 4200,
                    kills: 0,
                    deaths: 1,
                    assists: 11,
                    cs: 18,
                    item_ids: vec![3504],
                },
                LivePlayerGold {
                    champion: "Jinx".into(),
                    position: "adc".into(),
                    is_me: false,
                    item_gold: 6100,
                    kills: 4,
                    deaths: 3,
                    assists: 4,
                    cs: 162,
                    item_ids: vec![3006, 3031],
                },
            ];
            let next_buy = compute_live_next_buy(1140.0, "Lucian", "adc", 1650, &[3508, 3006], &enemies);
            LiveHudSnapshot {
                active: true,
                is_mock: true,
                mock_scenario: Some("tanks".into()),
                game_time_sec: 1140.0,
                clock: "19:00".into(),
                game_mode: "CLASSIC".into(),
                champion: "Lucian".into(),
                role: "adc".into(),
                level: 11,
                current_gold: 1650,
                kills: 4,
                deaths: 2,
                assists: 5,
                cs: 156,
                cs_per_min: 8.2,
                projected_cs_10: None,
                ward_score: 16.0,
                has_control_ward: true,
                has_farsight: true,
                has_yellow_trinket: false,
                ally_item_gold: 29400,
                enemy_item_gold: 28900,
                team_gold_diff: 500,
                lane_gold_diff: Some(850),
                lane_opponent: Some("Jinx".into()),
                my_completed_items: 2,
                opp_completed_items: Some(2),
                item_spike_label: Some("2v2".into()),
                kill_streak: 2,
                shutdown_gold: 0,
                objectives: LiveObjectives {
                    ally_dragons: 2,
                    enemy_dragons: 1,
                    ally_grubs: 3,
                    enemy_grubs: 3,
                    ally_barons: 0,
                    enemy_barons: 0,
                    ally_towers: 3,
                    enemy_towers: 2,
                    soul_status: None,
                },
                tempo: Some(LiveTempo {
                    label: "4v5 · 16s".into(),
                    favorable: false,
                }),
                man_advantage: None,
                next_buy,
                focuses: vec![
                    LiveFocusTrack { title: "Buy control wards".into(), metric: "control_wards".into(), current: 1.0, threshold: 2.0, op: ">=".into(), passing: false },
                    LiveFocusTrack { title: "Survive early game".into(), metric: "early_deaths".into(), current: 1.0, threshold: 1.0, op: "<=".into(), passing: true },
                ],
                nudges: vec![EarpieceNudge {
                    severity: "info".into(),
                    title: "Recall window (1650g in bag)".into(),
                    body: "Crash mid wave and finish armor pen + anti-heal before 3rd Dragon spawns.".into(),
                }],
                allies: vec![],
                enemies,
            }
        }
        "farsight" => {
            let enemies = vec![LivePlayerGold {
                champion: "Aatrox".into(),
                position: "top".into(),
                is_me: false,
                item_gold: 5400,
                kills: 5,
                deaths: 1,
                assists: 2,
                cs: 124,
                item_ids: vec![3047, 6610],
            }];
            let next_buy = compute_live_next_buy(875.0, "Lucian", "adc", 1150, &[3508, 3006], &enemies);
            LiveHudSnapshot {
                active: true,
                is_mock: true,
                mock_scenario: Some("farsight".into()),
                game_time_sec: 875.0,
                clock: "14:35".into(),
                game_mode: "CLASSIC".into(),
                champion: "Lucian".into(),
                role: "adc".into(),
                level: 9,
                current_gold: 1150,
                kills: 3,
                deaths: 1,
                assists: 4,
                cs: 114,
                cs_per_min: 7.8,
                projected_cs_10: None,
                ward_score: 11.5,
                has_control_ward: false,
                has_farsight: false,
                has_yellow_trinket: true,
                ally_item_gold: 21500,
                enemy_item_gold: 20400,
                team_gold_diff: 1100,
                lane_gold_diff: Some(920),
                lane_opponent: Some("Smolder".into()),
                my_completed_items: 1,
                opp_completed_items: Some(1),
                item_spike_label: Some("1v1".into()),
                kill_streak: 3,
                shutdown_gold: 450,
                objectives: LiveObjectives {
                    ally_dragons: 1,
                    enemy_dragons: 1,
                    ally_grubs: 4,
                    enemy_grubs: 2,
                    ally_barons: 0,
                    enemy_barons: 0,
                    ally_towers: 1,
                    enemy_towers: 0,
                    soul_status: None,
                },
                tempo: None,
                man_advantage: None,
                next_buy,
                focuses: vec![
                    LiveFocusTrack { title: "Buy control wards".into(), metric: "control_wards".into(), current: 0.0, threshold: 2.0, op: ">=".into(), passing: false },
                    LiveFocusTrack { title: "Survive early game".into(), metric: "early_deaths".into(), current: 1.0, threshold: 1.0, op: "<=".into(), passing: true },
                ],
                nudges: build_earpiece_nudges(875.0, "adc", 9, 1150, 3, 1, 7.8, false, false, true, Some(920)),
                allies: vec![],
                enemies,
            }
        }
        _ => {
            // Default "ahead": fed enemy Zed assassin threatening a snowballing ADC
            let enemies = vec![
                LivePlayerGold {
                    champion: "Zed".into(),
                    position: "mid".into(),
                    is_me: false,
                    item_gold: 6200,
                    kills: 7,
                    deaths: 1,
                    assists: 2,
                    cs: 138,
                    item_ids: vec![3142, 6692],
                },
                LivePlayerGold {
                    champion: "Smolder".into(),
                    position: "adc".into(),
                    is_me: false,
                    item_gold: 4600,
                    kills: 1,
                    deaths: 3,
                    assists: 2,
                    cs: 112,
                    item_ids: vec![3508],
                },
            ];
            let next_buy = compute_live_next_buy(930.0, "Lucian", "adc", 1450, &[3508, 3006], &enemies);
            LiveHudSnapshot {
                active: true,
                is_mock: true,
                mock_scenario: Some("ahead".into()),
                game_time_sec: 930.0,
                clock: "15:30".into(),
                game_mode: "CLASSIC".into(),
                champion: "Lucian".into(),
                role: "adc".into(),
                level: 10,
                current_gold: 1450,
                kills: 4,
                deaths: 1,
                assists: 3,
                cs: 121,
                cs_per_min: 7.8,
                projected_cs_10: None,
                ward_score: 14.5,
                has_control_ward: true,
                has_farsight: true,
                has_yellow_trinket: false,
                ally_item_gold: 23400,
                enemy_item_gold: 22150,
                team_gold_diff: 1250,
                lane_gold_diff: Some(1120),
                lane_opponent: Some("Smolder".into()),
                my_completed_items: 2,
                opp_completed_items: Some(1),
                item_spike_label: Some("2v1".into()),
                kill_streak: 5,
                shutdown_gold: 700,
                objectives: LiveObjectives {
                    ally_dragons: 3,
                    enemy_dragons: 1,
                    ally_grubs: 4,
                    enemy_grubs: 2,
                    ally_barons: 0,
                    enemy_barons: 0,
                    ally_towers: 3,
                    enemy_towers: 1,
                    soul_status: Some("SOUL PT".into()),
                },
                tempo: Some(LiveTempo {
                    label: "5v3 · 24s".into(),
                    favorable: true,
                }),
                man_advantage: Some("5v3 · 24s".into()),
                next_buy,
                focuses: vec![
                    LiveFocusTrack { title: "Buy control wards".into(), metric: "control_wards".into(), current: 1.0, threshold: 2.0, op: ">=".into(), passing: false },
                    LiveFocusTrack { title: "Survive early game".into(), metric: "early_deaths".into(), current: 1.0, threshold: 1.0, op: "<=".into(), passing: true },
                ],
                nudges: build_earpiece_nudges(930.0, "adc", 10, 1450, 4, 1, 7.8, true, true, false, Some(1120)),
                allies: vec![],
                enemies,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_live_client_payload_and_generates_live_next_buy_and_nudges() {
        let payload = json!({
            "gameData": { "gameTime": 900.0, "gameMode": "CLASSIC" },
            "activePlayer": { "riotId": "Baja#42069", "riotIdGameName": "Baja", "level": 9, "currentGold": 1100.0 },
            "allPlayers": [
                {
                    "riotId": "Baja#42069",
                    "riotIdGameName": "Baja",
                    "championName": "Lucian",
                    "position": "BOTTOM",
                    "team": "ORDER",
                    "isDead": false,
                    "respawnTimer": 0.0,
                    "scores": { "kills": 4, "deaths": 1, "assists": 2, "creepScore": 115, "wardScore": 12.0 },
                    "items": [
                        { "itemID": 3508, "price": 3150, "count": 1 },
                        { "itemID": 6675, "price": 2650, "count": 1 },
                        { "itemID": 3340, "price": 0, "count": 1 }
                    ]
                },
                {
                    "riotId": "AllyJgl#NA1",
                    "riotIdGameName": "AllyJgl",
                    "championName": "Viego",
                    "position": "JUNGLE",
                    "team": "ORDER",
                    "isDead": false,
                    "respawnTimer": 0.0,
                    "scores": { "kills": 2, "deaths": 1, "assists": 4, "creepScore": 100, "wardScore": 10.0 },
                    "items": []
                },
                {
                    "riotId": "EnemyTop#NA1",
                    "riotIdGameName": "EnemyTop",
                    "championName": "Aatrox",
                    "position": "TOP",
                    "team": "CHAOS",
                    "isDead": true,
                    "respawnTimer": 22.0,
                    "scores": { "kills": 6, "deaths": 1, "assists": 2, "creepScore": 125, "wardScore": 9.0 },
                    "items": [{ "itemID": 6610, "price": 3100, "count": 1 }]
                },
                {
                    "riotId": "Enemy#NA1",
                    "riotIdGameName": "Enemy",
                    "championName": "Smolder",
                    "position": "BOTTOM",
                    "team": "CHAOS",
                    "isDead": false,
                    "respawnTimer": 0.0,
                    "scores": { "kills": 1, "deaths": 3, "assists": 1, "creepScore": 95, "wardScore": 8.0 },
                    "items": [{ "itemID": 3508, "price": 2600, "count": 1 }]
                }
            ],
            "events": {
                "Events": [
                    { "EventName": "ChampionKill", "EventTime": 300.0, "KillerName": "EnemyTop", "VictimName": "Baja" },
                    { "EventName": "ChampionKill", "EventTime": 420.0, "KillerName": "Baja", "VictimName": "Enemy" },
                    { "EventName": "ChampionKill", "EventTime": 560.0, "KillerName": "Baja", "VictimName": "Enemy" },
                    { "EventName": "ChampionKill", "EventTime": 720.0, "KillerName": "Baja", "VictimName": "Enemy" },
                    { "EventName": "ChampionKill", "EventTime": 860.0, "KillerName": "Baja", "VictimName": "EnemyTop" },
                    { "EventName": "DragonKill", "EventTime": 360.0, "KillerName": "AllyJgl" },
                    { "EventName": "DragonKill", "EventTime": 680.0, "KillerName": "AllyJgl" },
                    { "EventName": "DragonKill", "EventTime": 890.0, "KillerName": "AllyJgl" },
                    { "EventName": "HordeKill", "EventTime": 400.0, "KillerName": "AllyJgl" },
                    { "EventName": "HordeKill", "EventTime": 405.0, "KillerName": "AllyJgl" }
                ]
            }
        });
        let snap = parse_live_payload(&payload, &StaticData::default(), &[]).unwrap();
        assert_eq!(snap.champion, "Lucian");
        assert_eq!(snap.role, "adc");
        assert_eq!(snap.clock, "15:00");
        assert!(snap.lane_gold_diff.unwrap() > 1000);
        assert_eq!(snap.item_spike_label.as_deref(), Some("2v1"));
        assert_eq!(snap.kill_streak, 4);
        assert_eq!(snap.shutdown_gold, 600);
        assert_eq!(snap.objectives.ally_dragons, 3);
        assert_eq!(snap.objectives.ally_grubs, 2);
        assert_eq!(snap.objectives.soul_status.as_deref(), Some("SOUL PT"));
        let tempo = snap.tempo.expect("should detect 2v1 tempo advantage");
        assert!(tempo.favorable);
        assert_eq!(tempo.label, "2v1 · 22s");
        assert!(snap.nudges.iter().any(|n| n.title.contains("Farsight")));
        let nb = snap.next_buy.expect("should suggest anti-heal vs 6/1 Aatrox");
        assert_eq!(nb.tag, "ANTI-HEAL");
        assert!(nb.can_afford);
    }

    #[test]
    fn clears_anti_heal_callout_once_player_owns_executioners() {
        let enemies = vec![LivePlayerGold {
            champion: "Aatrox".into(),
            position: "top".into(),
            is_me: false,
            item_gold: 5000,
            kills: 6,
            deaths: 1,
            assists: 2,
            cs: 120,
            item_ids: vec![6610],
        }];
        let before = compute_live_next_buy(900.0, "Lucian", "adc", 1000, &[3508], &enemies);
        assert_eq!(before.unwrap().tag, "ANTI-HEAL");
        let after = compute_live_next_buy(900.0, "Lucian", "adc", 1000, &[3508, 3123], &enemies);
        assert!(after.is_none());
    }
}
