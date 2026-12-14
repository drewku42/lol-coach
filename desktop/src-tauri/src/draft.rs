// Live Champ Select Helper, Comp-Aware Situational Build Pivots, and Pre-Game Matchup Plan.
use crate::analysis::{round_dec, GameRecord};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageType {
    Ad,
    Ap,
    Hybrid,
}

#[derive(Debug, Clone)]
struct ChampTraits {
    dmg: DamageType,
    healing: bool,
    shielding: bool,
    hard_cc: bool,
    tank: bool,
    dive: bool,
    scaler: bool,
    early_bully: bool,
}

fn norm(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

fn traits_of(name: &str) -> ChampTraits {
    let n = norm(name);
    let in_list = |arr: &[&str]| arr.iter().any(|&x| x == n);

    let ap = in_list(&[
        "ahri", "akali", "amumu", "anivia", "annie", "aurelionsol", "aurora", "azir", "bard",
        "brand", "cassiopeia", "chogath", "diana", "ekko", "elise", "evelynn", "fiddlesticks",
        "fizz", "galio", "gragas", "gwen", "heimerdinger", "hwei", "ivern", "janna", "karma",
        "karthus", "kassadin", "katarina", "kayle", "kennen", "leblanc", "lillia", "lissandra",
        "lulu", "lux", "malphite", "malzahar", "maokai", "mel", "milio", "mordekaiser", "morgana",
        "nami", "neeko", "nidalee", "nunuwillump", "nunu", "orianna", "renataglasc", "rumble",
        "ryze", "seraphine", "singed", "sona", "soraka", "swain", "sylas", "syndra", "taliyah",
        "teemo", "twistedfate", "veigar", "velkoz", "vex", "viktor", "vladimir", "xerath", "yuumi",
        "zac", "ziggs", "zilean", "zoe", "zyra",
    ]);
    let hybrid = in_list(&[
        "corki", "ezreal", "jax", "kaisa", "kogmaw", "shaco", "shyvana", "smolder", "twitch",
        "udyr", "varus", "volibear", "warwick", "yone",
    ]);
    let dmg = if hybrid {
        DamageType::Hybrid
    } else if ap {
        DamageType::Ap
    } else {
        DamageType::Ad
    };

    let healing = in_list(&[
        "aatrox", "briar", "darius", "drmundo", "fiora", "illaoi", "irelia", "kayn", "maokai",
        "milio", "nami", "nilah", "olaf", "samira", "senna", "seraphine", "sona", "soraka",
        "swain", "sylas", "vladimir", "volibear", "warwick", "yuumi", "zac",
    ]);
    let shielding = in_list(&[
        "ambessa", "ivern", "janna", "karma", "leesin", "lulu", "lux", "milio", "mordekaiser",
        "nautilus", "orianna", "rakan", "riven", "seraphine", "sett", "shen", "sion", "tahmkench",
        "taric", "thresh", "udyr", "urgot", "viktor", "volibear", "yasuo", "yone", "yuumi",
    ]);
    let hard_cc = in_list(&[
        "ahri", "alistar", "amumu", "annie", "ashe", "blitzcrank", "braum", "galio", "leona",
        "lissandra", "lux", "malphite", "malzahar", "maokai", "morgana", "nautilus", "neeko",
        "ornn", "pantheon", "pyke", "rakan", "rammus", "rell", "renataglasc", "sejuani", "seraphine",
        "shen", "sion", "skarner", "syndra", "tahmkench", "taric", "thresh", "twistedfate", "varus",
        "veigar", "vi", "warwick", "zac", "zyra",
    ]);
    let tank = in_list(&[
        "alistar", "amumu", "braum", "chogath", "drmundo", "galio", "ksante", "leona", "malphite",
        "maokai", "nautilus", "ornn", "poppy", "rammus", "rell", "sejuani", "shen", "sion",
        "skarner", "tahmkench", "taric", "zac",
    ]);
    let dive = in_list(&[
        "akali", "ambessa", "briar", "camille", "diana", "ekko", "evelynn", "fizz", "hecarim",
        "irelia", "jarvaniv", "jax", "katarina", "kayn", "khazix", "leblanc", "leesin", "masteryi",
        "naafiri", "nocturne", "pantheon", "pyke", "qiyana", "rengar", "shaco", "talon", "vi",
        "viego", "wukong", "xinzhao", "yasuo", "yone", "zed",
    ]);
    let scaler = in_list(&[
        "aphelios", "aurelionsol", "azir", "belveth", "chogath", "gwen", "jinx", "kaisa",
        "karthus", "kassadin", "kayle", "kindred", "kogmaw", "masteryi", "nasus", "nilah",
        "senna", "sivir", "smolder", "sona", "syndra", "twitch", "vayne", "veigar", "viktor",
        "vladimir", "zeri",
    ]);
    let early_bully = in_list(&[
        "caitlyn", "darius", "draven", "elise", "kalista", "leblanc", "leesin", "lucian",
        "missfortune", "olaf", "pantheon", "pyke", "renekton", "rumble", "samira", "tristana",
        "varus", "xinzhao",
    ]);

    ChampTraits {
        dmg,
        healing,
        shielding,
        hard_cc,
        tank,
        dive,
        scaler,
        early_bully,
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftInput {
    pub my_role: String,
    pub my_champion: Option<String>,
    pub enemy_laner: Option<String>,
    #[serde(default)]
    pub allies: Vec<String>,
    #[serde(default)]
    pub enemies: Vec<String>,
    #[serde(default)]
    pub bans: Vec<String>,
}

pub fn analyze_draft(
    input: &DraftInput,
    records: &[GameRecord],
    opgg_data: Option<&Value>,
    active_focuses: &[Value],
) -> Value {
    let role = input.my_role.trim().to_lowercase();
    let my_champ = input
        .my_champion
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    // 1. Analyze ally damage profile (excluding current player's slot if evaluating picks)
    let mut ally_ad = 0usize;
    let mut ally_ap = 0usize;
    let mut ally_tanks = 0usize;
    let mut ally_cc = 0usize;
    for a in &input.allies {
        if a.trim().is_empty() {
            continue;
        }
        let t = traits_of(a);
        match t.dmg {
            DamageType::Ad => ally_ad += 1,
            DamageType::Ap => ally_ap += 1,
            DamageType::Hybrid => {
                ally_ad += 1;
                ally_ap += 1;
            }
        }
        if t.tank {
            ally_tanks += 1;
        }
        if t.hard_cc {
            ally_cc += 1;
        }
    }

    // 2. Analyze enemy threats
    let mut healers = Vec::new();
    let mut shielders = Vec::new();
    let mut hard_cc = Vec::new();
    let mut tanks = Vec::new();
    let mut divers = Vec::new();
    let mut scalers = Vec::new();
    let mut enemy_ap = 0usize;
    let mut enemy_ad = 0usize;

    for e in &input.enemies {
        let name = e.trim();
        if name.is_empty() {
            continue;
        }
        let t = traits_of(name);
        if t.healing {
            healers.push(name.to_string());
        }
        if t.shielding {
            shielders.push(name.to_string());
        }
        if t.hard_cc {
            hard_cc.push(name.to_string());
        }
        if t.tank {
            tanks.push(name.to_string());
        }
        if t.dive {
            divers.push(name.to_string());
        }
        if t.scaler {
            scalers.push(name.to_string());
        }
        match t.dmg {
            DamageType::Ap => enemy_ap += 1,
            DamageType::Ad => enemy_ad += 1,
            DamageType::Hybrid => {
                enemy_ap += 1;
                enemy_ad += 1;
            }
        }
    }

    let mut threats = Vec::new();
    if !healers.is_empty() {
        threats.push(json!({
            "kind": "healing",
            "label": "Heavy Sustain / Healing",
            "severity": if healers.len() >= 2 { "high" } else { "medium" },
            "champions": healers,
        }));
    }
    if tanks.len() >= 2 || (tanks.len() == 1 && ally_ad >= 3) {
        threats.push(json!({
            "kind": "tanks",
            "label": "Armor-Stacking Frontline",
            "severity": if tanks.len() >= 2 { "high" } else { "medium" },
            "champions": tanks,
        }));
    }
    if hard_cc.len() >= 2 {
        threats.push(json!({
            "kind": "cc",
            "label": "Pick & Hard CC Threat",
            "severity": if hard_cc.len() >= 3 { "high" } else { "medium" },
            "champions": hard_cc,
        }));
    }
    if divers.len() >= 2 {
        threats.push(json!({
            "kind": "dive",
            "label": "Backline Dive / Assassins",
            "severity": if divers.len() >= 3 { "high" } else { "medium" },
            "champions": divers,
        }));
    }
    if shielders.len() >= 2 {
        threats.push(json!({
            "kind": "shields",
            "label": "Heavy Shielding",
            "severity": "medium",
            "champions": shielders,
        }));
    }
    if enemy_ap >= 3 {
        threats.push(json!({
            "kind": "ap_burst",
            "label": "Heavy Magic Damage",
            "severity": "high",
            "champions": input.enemies.iter().filter(|e| traits_of(e).dmg == DamageType::Ap).cloned().collect::<Vec<_>>(),
        }));
    }
    if enemy_ad >= 4 {
        threats.push(json!({
            "kind": "ad_heavy",
            "label": "Heavy Physical Damage",
            "severity": "medium",
            "champions": input.enemies.iter().filter(|e| matches!(traits_of(e).dmg, DamageType::Ad | DamageType::Hybrid)).cloned().collect::<Vec<_>>(),
        }));
    }

    // 3. Comp-aware situational item & rune pivots
    let mut pivots = Vec::new();
    let is_adc = role == "adc";
    let my_dmg = my_champ.map(|c| traits_of(c).dmg).unwrap_or(if is_adc { DamageType::Ad } else { DamageType::Ad });

    if !healers.is_empty() {
        let item = match my_dmg {
            DamageType::Ap => "Oblivion Orb (800g) → Morellonomicon",
            _ => "Executioner's Calling (800g) → Mortal Reminder",
        };
        pivots.push(json!({
            "priority": if healers.len() >= 2 { "high" } else { "medium" },
            "category": "Anti-Heal",
            "item": item,
            "when": "After 1st core item (or 2nd if lane is quiet)",
            "reason": format!("Cuts healing from {} in skirmishes and dragon fights.", healers.join(", ")),
        }));
    }
    if tanks.len() >= 2 || (tanks.len() == 1 && ally_ad >= 3 && my_dmg != DamageType::Ap) {
        let item = match my_dmg {
            DamageType::Ap => "Void Staff / Cryptbloom + Liandry's",
            _ => "Lord Dominik's Regards (3rd item) + Cut Down rune",
        };
        pivots.push(json!({
            "priority": "high",
            "category": "Anti-Tank",
            "item": item,
            "when": "3rd item spike (do not delay to 4th)",
            "reason": format!("{} will stack armor early against your comp.", tanks.join(", ")),
        }));
    }
    if hard_cc.iter().any(|c| matches!(norm(c).as_str(), "malzahar" | "lissandra" | "amumu" | "ashe" | "leona" | "morgana" | "twistedfate"))
        || hard_cc.len() >= 3
    {
        pivots.push(json!({
            "priority": "high",
            "category": "CC Survival",
            "item": if is_adc { "Cleanse (spell) or Quicksilver Sash (1300g) → Mercurial Scimitar" } else { "Mercury's Treads / Banshee's Veil / Cleanse" },
            "when": "In Champ Select (Cleanse) or after 2 core items (QSS)",
            "reason": format!("Key pick CC from {} can end fights instantly if you get caught.", hard_cc.join(", ")),
        }));
    }
    if enemy_ap >= 3 {
        pivots.push(json!({
            "priority": "medium",
            "category": "Magic Resist",
            "item": if my_dmg == DamageType::Ap { "Banshee's Veil / Mercury's Treads" } else { "Hexdrinker (1300g) → Maw of Malmortius" },
            "when": "Sit on component after 2 items if enemy AP is fed",
            "reason": "3+ magic damage threats — a single MR component massively increases survival.",
        }));
    }
    if enemy_ad >= 4 {
        pivots.push(json!({
            "priority": "medium",
            "category": "Armor Value",
            "item": if my_dmg == DamageType::Ap { "Zhonya's Hourglass / Plated Steelcaps" } else { "Plated Steelcaps / Guardian Angel (4th)" },
            "when": "Defensive boots if behind or 4th item into full-AD skirmishes",
            "reason": "4+ physical damage threats — early armor gets huge value across the entire enemy team.",
        }));
    }
    if divers.len() >= 2 && is_adc {
        pivots.push(json!({
            "priority": "medium",
            "category": "Anti-Dive",
            "item": "Guardian Angel / Bloodthirster (plus Barrier/Exhaust)",
            "when": "3rd–4th item once teamfights start",
            "reason": format!("{} want to jump directly onto you — hold dash/Flash for their engage.", divers.join(", ")),
        }));
    }

    // 4. Recommend picks from the player's own champion pool in this role
    let unavailable: HashSet<String> = input
        .bans
        .iter()
        .chain(input.allies.iter())
        .chain(input.enemies.iter())
        .map(|s| norm(s))
        .filter(|s| !s.is_empty())
        .collect();

    let mut pool: HashMap<String, (usize, usize, f64, f64)> = HashMap::new();
    for g in records.iter().filter(|r| !r.remake) {
        if g.role.as_deref() != Some(role.as_str()) {
            continue;
        }
        let e = pool.entry(g.champion.clone()).or_insert((0, 0, 0.0, 0.0));
        e.0 += 1;
        if g.win {
            e.1 += 1;
        }
        e.2 += (g.kills + g.assists) as f64 / (g.deaths.max(1) as f64);
        e.3 += g.gold_diff_at_15.unwrap_or(0.0);
    }

    let mut recommendations: Vec<(f64, Value)> = Vec::new();
    for (champ, (games, wins, kda_sum, gd15_sum)) in pool {
        if unavailable.contains(&norm(&champ)) && my_champ.map(norm) != Some(norm(&champ)) {
            continue;
        }
        let wr = 100.0 * wins as f64 / games.max(1) as f64;
        let avg_kda = kda_sum / games.max(1) as f64;
        let avg_gd15 = gd15_sum / games.max(1) as f64;
        let t = traits_of(&champ);

        let mut score = wr * 0.55 + (games.min(10) as f64) * 3.2 + avg_kda.min(7.0) * 3.5;
        let mut reasons = vec![format!(
            "{}W–{}L ({:.0}% WR, {:.1} KDA) in your recent {} games",
            wins,
            games - wins,
            wr,
            avg_kda,
            role.to_uppercase()
        )];

        if avg_gd15 >= 500.0 {
            score += 6.0;
            reasons.push(format!("Averaging +{}g @ 15:00", avg_gd15.round() as i64));
        }
        if ally_ad >= 3 && ally_ap == 0 && matches!(t.dmg, DamageType::Ap | DamageType::Hybrid) {
            score += 12.0;
            reasons.push("Adds needed magic/hybrid damage to a heavy-AD team".to_string());
        }
        if ally_ap >= 3 && ally_ad == 0 && t.dmg == DamageType::Ad {
            score += 10.0;
            reasons.push("Balances heavy-AP team with consistent AD DPS".to_string());
        }
        if !scalers.is_empty() && t.early_bully {
            score += 5.0;
            reasons.push(format!("Strong early lane pressure to punish {}", scalers.join("/")));
        }
        if !tanks.is_empty() && matches!(norm(&champ).as_str(), "vayne" | "kaisa" | "kogmaw" | "varus" | "gwen" | "brand") {
            score += 7.0;
            reasons.push("High tank-shredding DPS against enemy frontline".to_string());
        }

        recommendations.push((
            score,
            json!({
                "champion": champ,
                "score": round_dec(score, 0),
                "games": games,
                "winRate": wr.round() as i64,
                "kdaRatio": round_dec(avg_kda, 2),
                "reasons": reasons,
                "source": "your-pool",
            }),
        ));
    }
    recommendations.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    recommendations.truncate(4);

    // 5. Structured Pre-Game Game Plan (Early / Mid / Win Condition)
    let champ_label = my_champ.unwrap_or("your pick");
    let enemy_lane = input
        .enemy_laner
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let my_t = my_champ.map(traits_of);

    let early_plan = if let Some(mu) = opgg_data {
        let adv = mu["laneAdvantage"].as_str().unwrap_or("");
        let style = mu["playStyle"].as_str().unwrap_or("");
        let tip = mu["tip"].as_str().unwrap_or("");
        let mut s = String::new();
        if !adv.is_empty() {
            s.push_str(&format!("Lane advantage: {adv}. "));
        }
        if !style.is_empty() {
            s.push_str(&format!("Recommended tempo: {style}. "));
        }
        if !tip.is_empty() {
            s.push_str(tip);
        } else if my_t.as_ref().map(|x| x.early_bully).unwrap_or(false) {
            s.push_str("Play for level-2 priority and short trades, but hold your first ward for ~2:55 against the first jungle clear.");
        } else {
            s.push_str("Prioritize clean CS through level 6 and trade around enemy cooldowns.");
        }
        s
    } else if my_t.as_ref().map(|x| x.early_bully).unwrap_or(false) {
        format!(
            "{champ_label} spikes early{} — fight for level-2 push and punish CS, but drop a river/tri-bush ward around 2:55 before extending.",
            enemy_lane.map(|e| format!(" into {e}")).unwrap_or_default()
        )
    } else {
        format!(
            "Focus on clean CS @ 10 (70+) and avoid forcing coin-flip fights before your first item spike{}.",
            enemy_lane.map(|e| format!(" vs {e}")).unwrap_or_default()
        )
    };

    let mid_plan = if !scalers.is_empty() {
        format!(
            "Enemy has scaling threats ({}) — rotate mid after first bot tower (~13–15m), swap to Farsight (Blue), and force Dragon/Herald fights on your 2-item spike before they come online.",
            scalers.join(", ")
        )
    } else if !divers.is_empty() {
        format!(
            "Enemy dive threats ({}) punish solo sidelaning — catch side waves only up to river, stay mid with your support, and hold defensive mobility until they commit.",
            divers.join(", ")
        )
    } else {
        "Rotate mid once bot tower falls, shove mid wave 60s before Dragon/Baron, and avoid unwarded river face-checks with a bounty.".to_string()
    };

    let win_con = if !pivots.is_empty() {
        let first_p = &pivots[0];
        format!(
            "Key item pivot: {} ({}). Protect your shutdown between 14:00–25:00.",
            first_p["item"].as_str().unwrap_or(""),
            first_p["category"].as_str().unwrap_or("")
        )
    } else {
        "Play around objective timers (shove mid → base → setup vision 30s early) and convert early gold leads without gifting shutdowns.".to_string()
    };

    let focus_reminders: Vec<String> = active_focuses
        .iter()
        .filter_map(|f| {
            let title = f["title"].as_str()?;
            let rule = f["rule"].as_str().unwrap_or("");
            Some(format!("{title}: {rule}"))
        })
        .collect();

    let comp_warnings: Vec<String> = {
        let mut w = Vec::new();
        if ally_ad >= 4 && ally_ap == 0 {
            w.push("Full AD team comp — enemy frontline will stack armor.".to_string());
        } else if ally_ap >= 4 && ally_ad == 0 {
            w.push("Full AP team comp — enemy will stack Magic Resist.".to_string());
        }
        if ally_tanks == 0 && input.allies.len() >= 4 {
            w.push("Low frontline — play front-to-back around vision rather than forcing blind engages.".to_string());
        }
        w
    };

    // Compact prompt for optional 1-click AI Challenger Earpiece Brief
    let challenger_prompt = format!(
        "Give me a crisp 4-bullet Challenger Pre-Game Earpiece Brief I can read in 15 seconds on the loading screen.\n\
         My role: {} | My champion: {} | Lane opponent: {}\n\
         My team: {} | Enemy team: {}\n\
         Detected enemy threats: {}\n\
         Recommended situational pivots: {}\n\
         My active coaching focuses: {}\n\
         Format strictly as 4 tight bullets: (1) Levels 1-6 lane plan, (2) Primary threat & jungle watch, (3) Mid-game win condition & macro clock, (4) Exact build/rune tweak to remember.",
        role.to_uppercase(),
        champ_label,
        enemy_lane.unwrap_or("unknown"),
        if input.allies.is_empty() { "unknown".to_string() } else { input.allies.join(", ") },
        if input.enemies.is_empty() { "unknown".to_string() } else { input.enemies.join(", ") },
        threats.iter().filter_map(|t| t["label"].as_str()).collect::<Vec<_>>().join(", "),
        pivots.iter().filter_map(|p| p["item"].as_str()).collect::<Vec<_>>().join("; "),
        if focus_reminders.is_empty() { "none set".to_string() } else { focus_reminders.join(" | ") },
    );

    json!({
        "role": role,
        "myChampion": my_champ,
        "enemyLaner": enemy_lane,
        "recommendations": recommendations.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        "teamProfile": {
            "ad": ally_ad,
            "ap": ally_ap,
            "tanks": ally_tanks,
            "hardCc": ally_cc,
            "warnings": comp_warnings,
        },
        "enemyThreats": threats,
        "situationalPivots": pivots,
        "gamePlan": {
            "early": early_plan,
            "mid": mid_plan,
            "winCondition": win_con,
            "focusReminders": focus_reminders,
        },
        "challengerPrompt": challenger_prompt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_healing_tank_and_cc_pivots() {
        let input = DraftInput {
            my_role: "adc".into(),
            my_champion: Some("Lucian".into()),
            enemy_laner: Some("Smolder".into()),
            allies: vec!["Garen".into(), "Viego".into(), "Yasuo".into(), "Lucian".into(), "Thresh".into()],
            enemies: vec!["Aatrox".into(), "Amumu".into(), "Malzahar".into(), "Smolder".into(), "Soraka".into()],
            bans: vec![],
        };
        let out = analyze_draft(&input, &[], None, &[]);
        let pivots = out["situationalPivots"].as_array().unwrap();
        let categories: Vec<&str> = pivots.iter().filter_map(|p| p["category"].as_str()).collect();
        assert!(categories.contains(&"Anti-Heal"));
        assert!(categories.contains(&"CC Survival"));
        assert!(categories.contains(&"Anti-Tank"));
    }

    #[test]
    fn filters_out_banned_champions_from_recommendations() {
        let input = DraftInput {
            my_role: "adc".into(),
            my_champion: None,
            enemy_laner: Some("Vayne".into()),
            allies: vec!["Darius".into(), "Viego".into(), "Zed".into()],
            enemies: vec!["Vayne".into()],
            bans: vec!["Lucian".into()],
        };
        let rec = GameRecord {
            match_id: "NA1_1".into(),
            start: 1000,
            end: 2000,
            queue: "ranked_solo".into(),
            remake: false,
            win: true,
            champion: "Lucian".into(),
            role: Some("adc".into()),
            minutes: 30.0,
            kills: 15,
            deaths: 2,
            assists: 10,
            cs_per_min: 7.5,
            gold_per_min: 520.0,
            damage_per_min: 1100.0,
            damage_share: Some(30.0),
            kill_participation: Some(65.0),
            vision_per_min: 0.8,
            control_wards: 1,
            time_dead_pct: 5.0,
            kda: "15/2/10".into(),
            vs: Some("Vayne".into()),
            cs_at_10: Some(74.0),
            cs_diff_at_10: Some(12.0),
            gold_diff_at_10: Some(800.0),
            gold_diff_at_15: Some(1500.0),
            xp_diff_at_15: Some(500.0),
            team_gold_diff_at_15: Some(2000.0),
            death_events: None,
        };
        let rec2 = GameRecord { champion: "Kai'Sa".into(), ..rec.clone() };
        let out = analyze_draft(&input, &[rec, rec2], None, &[]);
        let recs = out["recommendations"].as_array().unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0]["champion"], "Kai'Sa");
    }
}
