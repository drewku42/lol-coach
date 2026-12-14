// Tact v0.6 — 5-Factor Draft Engine (Mastery + Recent WR + Pairwise OP.GG Counters +
// Duo/Comp Synergy + AD/AP Balance + Blind-Pick Safety) & Archetype-Aware Situational Build Pivots.
use crate::analysis::{round_dec, GameRecord};
use crate::riot::ChampionMastery;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageType {
    Ad,
    Ap,
    Hybrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildArchetype {
    CritAdc,
    OnHitAdc,
    LethalityAd,
    ApCarry,
    AdBruiser,
    Tank,
    Enchanter,
}

#[derive(Debug, Clone)]
pub struct ChampTraits {
    pub dmg: DamageType,
    pub archetype: BuildArchetype,
    pub healing: bool,
    pub shielding: bool,
    pub hard_cc: bool,
    pub tank: bool,
    pub dive: bool,
    pub scaler: bool,
    pub early_bully: bool,
    pub blind_safe: bool,
    pub enchanter: bool,
    pub engage_supp: bool,
}

pub fn norm_champ(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

pub fn traits_of(name: &str) -> ChampTraits {
    let n = norm_champ(name);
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
    let blind_safe = in_list(&[
        "ahri", "ashe", "caitlyn", "corki", "ezreal", "gragas", "jhin", "jinx", "kaisa",
        "karma", "leesin", "lulu", "lux", "missfortune", "nami", "nautilus", "orianna", "ornn",
        "renataglasc", "sejuani", "sivir", "syndra", "thresh", "varus", "vi", "viktor", "xayah",
    ]);
    let enchanter = in_list(&[
        "janna", "karma", "lulu", "milio", "nami", "renataglasc", "seraphine", "sona", "soraka",
        "yuumi",
    ]);
    let engage_supp = in_list(&[
        "alistar", "blitzcrank", "braum", "leona", "maokai", "nautilus", "pyke", "rakan", "rell",
        "tahmkench", "taric", "thresh",
    ]);

    let on_hit_adc = in_list(&["kaisa", "kogmaw", "vayne", "varus", "kalista", "twitch", "zeri"]);
    let crit_adc = in_list(&[
        "aphelios", "ashe", "caitlyn", "corki", "draven", "ezreal", "jhin", "jinx", "lucian",
        "missfortune", "nilah", "samira", "sivir", "smolder", "tristana", "xayah", "yunara",
    ]);
    let lethality_ad = in_list(&[
        "khazix", "naafiri", "pyke", "qiyana", "rengar", "shaco", "talon", "zed", "graves",
        "kayn", "pantheon",
    ]);

    let archetype = if on_hit_adc {
        BuildArchetype::OnHitAdc
    } else if crit_adc {
        BuildArchetype::CritAdc
    } else if lethality_ad {
        BuildArchetype::LethalityAd
    } else if enchanter {
        BuildArchetype::Enchanter
    } else if tank {
        BuildArchetype::Tank
    } else if ap {
        BuildArchetype::ApCarry
    } else {
        BuildArchetype::AdBruiser
    };

    ChampTraits {
        dmg,
        archetype,
        healing,
        shielding,
        hard_cc,
        tank,
        dive,
        scaler,
        early_bully,
        blind_safe,
        enchanter,
        engage_supp,
    }
}

/// Checks if a champion from Mastery v4 plausibly fits the player's assigned role
/// so we don't suggest Jungle Vi when queued for ADC.
pub fn fits_role(name: &str, role: &str) -> bool {
    let n = norm_champ(name);
    let in_list = |arr: &[&str]| arr.iter().any(|&x| x == n);
    match role {
        "adc" => in_list(&[
            "aphelios", "ashe", "caitlyn", "corki", "draven", "ezreal", "jhin", "jinx", "kaisa",
            "kalista", "kogmaw", "lucian", "missfortune", "nilah", "samira", "senna", "seraphine",
            "sivir", "smolder", "swain", "tristana", "twitch", "varus", "vayne", "xayah", "yasuo",
            "yunara", "zeri", "ziggs",
        ]),
        "support" => in_list(&[
            "alistar", "bard", "blitzcrank", "brand", "braum", "hwei", "janna", "karma", "leona",
            "lulu", "lux", "maokai", "mel", "milio", "morgana", "nami", "nautilus", "neeko",
            "pantheon", "poppy", "pyke", "rakan", "rell", "renataglasc", "senna", "seraphine",
            "shaco", "sona", "soraka", "swain", "tahmkench", "taric", "thresh", "velkoz", "xerath",
            "yuumi", "zilean", "zyra",
        ]),
        "jungle" => in_list(&[
            "amumu", "belveth", "briar", "diana", "ekko", "elise", "evelynn", "fiddlesticks",
            "gragas", "graves", "hecarim", "ivern", "jarvaniv", "jax", "karthus", "kayn",
            "khazix", "kindred", "leesin", "lillia", "maokai", "masteryi", "nidalee", "nocturne",
            "nunuwillump", "nunu", "pantheon", "poppy", "rammus", "reksai", "rengar", "sejuani",
            "shaco", "shyvana", "skarner", "taliyah", "udyr", "vi", "viego", "volibear",
            "warwick", "wukong", "xinzhao", "zac", "zed", "zyra",
        ]),
        "mid" => in_list(&[
            "ahri", "akali", "akshan", "anivia", "annie", "aurelionsol", "aurora", "azir",
            "cassiopeia", "corki", "diana", "ekko", "fizz", "galio", "hwei", "irelia", "kassadin",
            "katarina", "leblanc", "lissandra", "lux", "malzahar", "mel", "naafiri", "neeko",
            "orianna", "pantheon", "qiyana", "ryze", "smolder", "swain", "sylas", "syndra",
            "taliyah", "talon", "tristana", "twistedfate", "veigar", "velkoz", "vex", "viktor",
            "vladimir", "xerath", "yasuo", "yone", "zed", "ziggs", "zoe",
        ]),
        "top" => in_list(&[
            "aatrox", "ambessa", "camille", "chogath", "darius", "drmundo", "fiora", "gangplank",
            "garen", "gnar", "gragas", "gwen", "heimerdinger", "illaoi", "irelia", "jax", "jayce",
            "kayle", "kennen", "kled", "ksante", "malphite", "mordekaiser", "nasus", "olaf",
            "ornn", "pantheon", "poppy", "quinn", "renekton", "riven", "rumble", "sett", "shen",
            "singed", "sion", "tahmkench", "teemo", "trundle", "tryndamere", "urgot", "vayne",
            "vladimir", "volibear", "warwick", "wukong", "yasuo", "yone", "yorick",
        ]),
        _ => true,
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

/// Optional live OP.GG pairwise matchup data fetched in parallel for top candidate picks.
#[derive(Debug, Clone, Default)]
pub struct CandidateMatchupSignal {
    pub head_to_head_wr: Option<f64>,
    pub head_to_head_games: i64,
    pub lane_advantage: Option<String>,
}

/// Returns up to `limit` candidate champions for this role from recent records + Mastery v4
/// so the caller can fetch parallel OP.GG matchup data before running `analyze_draft`.
pub fn candidate_pool_for_role(
    input: &DraftInput,
    records: &[GameRecord],
    masteries: &[ChampionMastery],
    limit: usize,
) -> Vec<String> {
    let role = input.my_role.trim().to_lowercase();
    let my_champ_norm = input.my_champion.as_deref().map(norm_champ);
    let unavailable: HashSet<String> = input
        .bans
        .iter()
        .chain(input.allies.iter())
        .chain(input.enemies.iter())
        .map(|s| norm_champ(s))
        .filter(|s| !s.is_empty())
        .collect();

    let mut scores: HashMap<String, (String, f64)> = HashMap::new();
    for g in records.iter().filter(|r| !r.remake) {
        if g.role.as_deref() != Some(role.as_str()) {
            continue;
        }
        let k = norm_champ(&g.champion);
        if unavailable.contains(&k) && my_champ_norm.as_deref() != Some(k.as_str()) {
            continue;
        }
        let e = scores.entry(k).or_insert((g.champion.clone(), 0.0));
        e.1 += 10.0 + if g.win { 3.0 } else { 0.0 };
    }

    for m in masteries {
        if !fits_role(&m.champion, &role) {
            continue;
        }
        let k = norm_champ(&m.champion);
        if unavailable.contains(&k) && my_champ_norm.as_deref() != Some(k.as_str()) {
            continue;
        }
        let pts_bonus = ((m.points as f64 / 20_000.0).min(8.0)) + (m.level.min(10) as f64) * 0.4;
        let e = scores.entry(k).or_insert((m.champion.clone(), 0.0));
        e.1 += pts_bonus;
    }

    let mut list: Vec<(String, f64)> = scores.into_values().collect();
    list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    list.into_iter().take(limit).map(|(c, _)| c).collect()
}

pub fn analyze_draft(
    input: &DraftInput,
    records: &[GameRecord],
    masteries: &[ChampionMastery],
    opgg_data: Option<&Value>,
    candidate_signals: &HashMap<String, CandidateMatchupSignal>,
    active_focuses: &[Value],
) -> Value {
    let role = input.my_role.trim().to_lowercase();
    let my_champ = input
        .my_champion
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let my_champ_norm = my_champ.map(norm_champ);

    // 1. Analyze ally damage profile (excluding my_champ slot for clean damage-ratio checks)
    let mut ally_ad = 0usize;
    let mut ally_ap = 0usize;
    let mut ally_tanks = 0usize;
    let mut ally_cc = 0usize;
    let mut ally_has_enchanter = false;
    let mut ally_has_engage = false;
    let mut ally_names_norm: HashSet<String> = HashSet::new();

    for a in &input.allies {
        let name = a.trim();
        if name.is_empty() {
            continue;
        }
        let an = norm_champ(name);
        ally_names_norm.insert(an.clone());
        let t = traits_of(name);
        if t.enchanter {
            ally_has_enchanter = true;
        }
        if t.engage_supp {
            ally_has_engage = true;
        }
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

    // Also compute allies excluding my own champion when scoring alternative picks
    let mut other_ally_ad = 0usize;
    let mut other_ally_ap = 0usize;
    for a in &input.allies {
        let an = norm_champ(a);
        if an.is_empty() || my_champ_norm.as_deref() == Some(an.as_str()) {
            continue;
        }
        match traits_of(a).dmg {
            DamageType::Ad => other_ally_ad += 1,
            DamageType::Ap => other_ally_ap += 1,
            DamageType::Hybrid => {
                other_ally_ad += 1;
                other_ally_ap += 1;
            }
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
    let heavy_armor_threat = tanks.len() >= 2 || (tanks.len() == 1 && ally_ad >= 3);
    if heavy_armor_threat {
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

    // 3. Archetype-aware situational item pivots (with Last Whisper exclusivity fixed!)
    let mut pivots = Vec::new();
    let is_adc = role == "adc";
    let my_traits = my_champ.map(traits_of);
    let my_arch = my_traits
        .as_ref()
        .map(|t| t.archetype)
        .unwrap_or(if is_adc {
            BuildArchetype::CritAdc
        } else {
            BuildArchetype::AdBruiser
        });
    let my_dmg = my_traits
        .as_ref()
        .map(|t| t.dmg)
        .unwrap_or(DamageType::Ad);

    let need_heal_cut = !healers.is_empty();
    let need_armor_pen = heavy_armor_threat && my_dmg != DamageType::Ap;

    // Combined Last Whisper rule: never recommend both LDR and Mortal Reminder simultaneously!
    if need_heal_cut && need_armor_pen && matches!(my_arch, BuildArchetype::CritAdc | BuildArchetype::LethalityAd) {
        pivots.push(json!({
            "priority": "high",
            "category": "Anti-Heal + Armor Pen (1 Slot)",
            "item": "Executioner's Calling (800g) → Mortal Reminder (3rd item)",
            "when": "Sit on 800g Executioner's after 1st–2nd item; finish Mortal Reminder 3rd (skip LDR)",
            "reason": format!(
                "Mortal Reminder and LDR are mutually exclusive — Mortal solves both {}'s healing and {}'s armor in one slot.",
                healers.join(", "),
                tanks.join(", ")
            ),
        }));
    } else {
        if need_heal_cut {
            let item = match my_arch {
                BuildArchetype::ApCarry | BuildArchetype::Enchanter => "Oblivion Orb (800g) → Morellonomicon",
                BuildArchetype::Tank => "Bramble Vest (800g) → Thornmail",
                BuildArchetype::AdBruiser => "Executioner's Calling (800g) → Chempunk Chainsword",
                _ => "Executioner's Calling (800g) → Mortal Reminder",
            };
            pivots.push(json!({
                "priority": if healers.len() >= 2 { "high" } else { "medium" },
                "category": "Anti-Heal",
                "item": item,
                "when": "Sit on 800g component after 1st core item if enemy sustain is winning fights",
                "reason": format!("Cuts healing from {} in skirmishes and dragon fights.", healers.join(", ")),
            }));
        }
        if need_armor_pen {
            let (item, when) = match my_arch {
                BuildArchetype::OnHitAdc => (
                    "Terminus (3rd item) + Blade of the Ruined King",
                    "3rd item spike — dual pen shreds armor & MR without sacrificing on-hit DPS",
                ),
                BuildArchetype::LethalityAd => (
                    "Serylda's Grudge / Lord Dominik's Regards (3rd item)",
                    "3rd item spike before tanks finish 2 armor items",
                ),
                BuildArchetype::AdBruiser => (
                    "Black Cleaver / Serylda's Grudge",
                    "2nd–3rd item to shred armor for your whole AD team",
                ),
                _ => (
                    "Lord Dominik's Regards (3rd item) + Cut Down rune",
                    "3rd item spike (do not delay to 4th)",
                ),
            };
            pivots.push(json!({
                "priority": "high",
                "category": "Anti-Tank",
                "item": item,
                "when": when,
                "reason": format!("{} will stack armor early against your comp.", tanks.join(", ")),
            }));
        } else if heavy_armor_threat && my_dmg == DamageType::Ap {
            pivots.push(json!({
                "priority": "high",
                "category": "Anti-Tank (AP)",
                "item": "Liandry's Torment + Void Staff / Cryptbloom",
                "when": "2nd–3rd item once frontline builds MR",
                "reason": format!("%HP burn + Magic Pen melts {} in front-to-back fights.", tanks.join(", ")),
            }));
        }
    }

    if shielders.len() >= 2 && matches!(my_arch, BuildArchetype::LethalityAd | BuildArchetype::AdBruiser) {
        pivots.push(json!({
            "priority": "medium",
            "category": "Anti-Shield",
            "item": "Serpent's Fang (2500g)",
            "when": "2nd–3rd item against double-shield comps",
            "reason": format!("Cuts 50% of shields from {} in teamfights.", shielders.join(", ")),
        }));
    }

    if hard_cc.iter().any(|c| {
        matches!(
            norm_champ(c).as_str(),
            "malzahar" | "lissandra" | "amumu" | "ashe" | "leona" | "morgana" | "twistedfate"
        )
    }) || hard_cc.len() >= 3
    {
        pivots.push(json!({
            "priority": "high",
            "category": "CC Survival",
            "item": if is_adc {
                "Cleanse (summoner) or Quicksilver Sash (1300g) → Mercurial Scimitar"
            } else {
                "Mercury's Treads / Banshee's Veil / Cleanse"
            },
            "when": "Cleanse in Champ Select, or sit on QSS after 2 core items",
            "reason": format!("Key pick CC from {} can end fights instantly if you get caught.", hard_cc.join(", ")),
        }));
    }

    if enemy_ap >= 3 {
        let mr_item = match my_arch {
            BuildArchetype::OnHitAdc => "Wit's End (3rd item) or Terminus",
            BuildArchetype::ApCarry => "Banshee's Veil / Mercury's Treads",
            BuildArchetype::Tank => "Kaenic Rookern / Force of Nature",
            _ => "Hexdrinker (1300g) → Maw of Malmortius",
        };
        pivots.push(json!({
            "priority": "medium",
            "category": "Magic Resist",
            "item": mr_item,
            "when": "After 2 core items if enemy AP is fed",
            "reason": "3+ magic damage threats — one MR slot massively increases effective HP.",
        }));
    }

    if enemy_ad >= 4 {
        let armor_item = match my_arch {
            BuildArchetype::ApCarry => "Zhonya's Hourglass + Plated Steelcaps",
            BuildArchetype::OnHitAdc => "Zhonya's Hourglass / Guardian Angel / Plated Steelcaps",
            BuildArchetype::Tank => "Frozen Heart / Thornmail + Plated Steelcaps",
            _ => "Plated Steelcaps (if behind) or Guardian Angel (4th)",
        };
        pivots.push(json!({
            "priority": "medium",
            "category": "Armor Value",
            "item": armor_item,
            "when": "Defensive boots if pressured, or 4th item into full-AD skirmishes",
            "reason": "4+ physical damage threats — armor gets huge value across the entire enemy team.",
        }));
    }

    if divers.len() >= 2 && is_adc {
        let anti_dive = match my_arch {
            BuildArchetype::OnHitAdc => "Zhonya's Hourglass (hybrid) or Guardian Angel + Barrier/Exhaust",
            _ => "Guardian Angel / Bloodthirster (plus Barrier/Exhaust)",
        };
        pivots.push(json!({
            "priority": "medium",
            "category": "Anti-Dive",
            "item": anti_dive,
            "when": "3rd–4th item once teamfights start",
            "reason": format!("{} want to jump directly onto you — hold dash/Flash for their engage.", divers.join(", ")),
        }));
    }

    // 4. 5-Factor Draft Scorer (Personal Comfort/Mastery + OP.GG Counter + Synergy + AD/AP Balance + Blind Safety)
    let unavailable: HashSet<String> = input
        .bans
        .iter()
        .chain(input.allies.iter())
        .chain(input.enemies.iter())
        .map(|s| norm_champ(s))
        .filter(|s| !s.is_empty())
        .collect();

    let mastery_map: HashMap<String, &ChampionMastery> = masteries
        .iter()
        .map(|m| (norm_champ(&m.champion), m))
        .collect();

    // Aggregate recent stats per champion in this role
    let mut recent_pool: HashMap<String, (String, usize, usize, f64, f64)> = HashMap::new();
    for g in records.iter().filter(|r| !r.remake) {
        if g.role.as_deref() != Some(role.as_str()) {
            continue;
        }
        let k = norm_champ(&g.champion);
        let e = recent_pool
            .entry(k)
            .or_insert((g.champion.clone(), 0, 0, 0.0, 0.0));
        e.1 += 1;
        if g.win {
            e.2 += 1;
        }
        e.3 += (g.kills + g.assists) as f64 / (g.deaths.max(1) as f64);
        e.4 += g.gold_diff_at_15.unwrap_or(0.0);
    }

    // Merge Mastery v4 picks that fit this role so your deep comfort pool is always included
    for m in masteries {
        if !fits_role(&m.champion, &role) || m.points < 10_000 {
            continue;
        }
        let k = norm_champ(&m.champion);
        recent_pool
            .entry(k)
            .or_insert((m.champion.clone(), 0, 0, 0.0, 0.0));
    }

    let enemy_lane = input
        .enemy_laner
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut recommendations: Vec<(f64, Value)> = Vec::new();
    for (k, (champ, games, wins, kda_sum, gd15_sum)) in recent_pool {
        if unavailable.contains(&k) && my_champ_norm.as_deref() != Some(k.as_str()) {
            continue;
        }
        let t = traits_of(&champ);
        let mast = mastery_map.get(&k).copied();
        let mut pred_wr = 50.0_f64;
        let mut factors: Vec<Value> = Vec::new();
        let mut reasons: Vec<String> = Vec::new();

        // Factor 1: Personal Comfort & Mastery (Bayesian shrinkage toward 50% with prior_n=8)
        let mut comfort_delta = 0.0_f64;
        if games > 0 {
            let raw_wr = 100.0 * wins as f64 / games as f64;
            let shrunk_wr = (wins as f64 + 4.0) / (games as f64 + 8.0) * 100.0;
            let avg_kda = kda_sum / games as f64;
            let avg_gd15 = gd15_sum / games as f64;
            comfort_delta += (shrunk_wr - 50.0) * 0.45;
            if avg_gd15 >= 450.0 {
                comfort_delta += 0.8;
            }
            reasons.push(format!(
                "{}W–{}L ({:.0}% WR, {:.1} KDA) in recent {}",
                wins,
                games - wins,
                raw_wr,
                avg_kda,
                role.to_uppercase()
            ));
        }
        if let Some(m) = mast {
            let exp_bonus = ((m.points as f64 / 50_000.0).min(1.6)) + if m.level >= 7 { 0.4 } else { 0.0 };
            comfort_delta += exp_bonus;
            if games == 0 {
                reasons.push(format!(
                    "Mastery Lv {} ({:.0}k pts) comfort pick",
                    m.level,
                    m.points as f64 / 1000.0
                ));
            }
        }
        comfort_delta = round_dec(comfort_delta.clamp(-3.5, 4.5), 1);
        if comfort_delta.abs() >= 0.2 {
            pred_wr += comfort_delta;
            factors.push(json!({ "label": "Comfort / Mastery", "delta": comfort_delta }));
        }

        // Factor 2: Live OP.GG Counter / Matchup WR vs Enemy Laner
        if let (Some(opp), Some(sig)) = (enemy_lane, candidate_signals.get(&k)) {
            if let Some(h2h_wr) = sig.head_to_head_wr {
                let mu_delta = round_dec(((h2h_wr - 50.0) * 0.65).clamp(-3.5, 3.5), 1);
                pred_wr += mu_delta;
                factors.push(json!({
                    "label": format!("vs {opp} (OP.GG)"),
                    "delta": mu_delta,
                }));
                reasons.push(format!(
                    "OP.GG matchup vs {opp}: {:.1}% WR ({}g)",
                    h2h_wr, sig.head_to_head_games
                ));
            }
        } else if enemy_lane.is_none() {
            // Factor 5 (when enemy not shown): Blind-pick safety
            let blind_delta = if t.blind_safe { 1.1 } else { -0.4 };
            pred_wr += blind_delta;
            factors.push(json!({
                "label": if t.blind_safe { "Safe Blind Pick" } else { "Counter-Prone Blind" },
                "delta": blind_delta,
            }));
        }

        // Factor 3: Team AD/AP Damage Ratio (staying inside 20–80% AD green zone)
        let dmg_delta = if other_ally_ad >= 3 && other_ally_ap == 0 {
            match t.dmg {
                DamageType::Ap => 2.2,
                DamageType::Hybrid => 1.5,
                DamageType::Ad => -0.9,
            }
        } else if other_ally_ap >= 3 && other_ally_ad == 0 {
            match t.dmg {
                DamageType::Ad => 2.4, // Full AP loses harder than full AD
                DamageType::Hybrid => 1.3,
                DamageType::Ap => -1.2,
            }
        } else {
            0.0
        };
        if dmg_delta != 0.0 {
            pred_wr += dmg_delta;
            let lbl = if dmg_delta > 0.0 {
                "Fixes AD/AP Balance"
            } else {
                "One-Dimensional Damage"
            };
            factors.push(json!({ "label": lbl, "delta": dmg_delta }));
            if dmg_delta > 0.0 {
                reasons.push("Balances your team's AD/AP damage profile".to_string());
            }
        }

        // Factor 4: Bot-lane & Comp Synergy
        let mut syn_delta = 0.0_f64;
        if is_adc {
            if k == "lucian" && (ally_names_norm.contains("nami") || ally_names_norm.contains("milio") || ally_has_enchanter) {
                syn_delta += 1.6;
                reasons.push("High bot-lane synergy with your Enchanter support".to_string());
            } else if matches!(k.as_str(), "kaisa" | "samira" | "draven" | "tristana") && ally_has_engage {
                syn_delta += 1.4;
                reasons.push("High all-in synergy with your Engage support".to_string());
            } else if matches!(k.as_str(), "jinx" | "kogmaw" | "twitch" | "vayne") && ally_has_enchanter {
                syn_delta += 1.3;
                reasons.push("Hypercarry peel synergy with your Enchanter support".to_string());
            }
        }
        if !scalers.is_empty() && t.early_bully {
            syn_delta += 0.9;
            reasons.push(format!("Early lane pressure to punish {}", scalers.join("/")));
        }
        if !tanks.is_empty() && matches!(t.archetype, BuildArchetype::OnHitAdc) {
            syn_delta += 1.2;
            reasons.push("High tank-shredding DPS into enemy frontline".to_string());
        }
        syn_delta = round_dec(syn_delta.clamp(-2.0, 2.8), 1);
        if syn_delta.abs() >= 0.2 {
            pred_wr += syn_delta;
            factors.push(json!({ "label": "Comp & Lane Synergy", "delta": syn_delta }));
        }

        let final_wr = round_dec(pred_wr.clamp(42.0, 62.0), 1);
        recommendations.push((
            final_wr,
            json!({
                "champion": champ,
                "predictedWinRate": final_wr,
                "games": games,
                "masteryLevel": mast.map(|m| m.level),
                "masteryPoints": mast.map(|m| m.points),
                "winRate": if games > 0 { json!((100.0 * wins as f64 / games as f64).round() as i64) } else { Value::Null },
                "factors": factors,
                "reasons": reasons,
            }),
        ));
    }

    recommendations.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    recommendations.truncate(4);

    // 5. Deterministic 3-Phase Pre-Game Plan
    let champ_label = my_champ.unwrap_or("your pick");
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
        } else if my_traits.as_ref().map(|x| x.early_bully).unwrap_or(false) {
            s.push_str("Play for level-2 push and short trades, but drop your first ward around 2:55 before the enemy jungler finishes their first clear.");
        } else {
            s.push_str("Prioritize clean CS through level 6 (target 70+ @ 10m) and trade around enemy cooldowns.");
        }
        s
    } else if my_traits.as_ref().map(|x| x.early_bully).unwrap_or(false) {
        format!(
            "{champ_label} spikes early{} — fight for level-2 push and punish CS, but drop a river/tri-bush ward at ~2:55 before extending.",
            enemy_lane.map(|e| format!(" into {e}")).unwrap_or_default()
        )
    } else {
        format!(
            "Focus on clean CS @ 10 (70+) and avoid coin-flip skirmishes before your 1-item spike{}.",
            enemy_lane.map(|e| format!(" vs {e}")).unwrap_or_default()
        )
    };

    let mid_plan = if !scalers.is_empty() {
        format!(
            "Enemy scaling threats ({}) — rotate mid after first bot tower (~13–15m), swap to Farsight (Blue), and force Dragon/Herald fights on your 2-item spike.",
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
            w.push("Full AD team comp — enemy frontline will stack armor early.".to_string());
        } else if ally_ap >= 4 && ally_ad == 0 {
            w.push("Full AP team comp — enemy team gets huge value from Magic Resist.".to_string());
        }
        if ally_tanks == 0 && input.allies.len() >= 4 {
            w.push("Low frontline — play front-to-back around vision rather than blind engages.".to_string());
        }
        if ally_cc <= 1 && input.allies.len() >= 4 {
            w.push("Low hard CC — play around objective setups rather than chasing picks.".to_string());
        }
        w
    };

    json!({
        "role": role,
        "myChampion": my_champ,
        "enemyLaner": enemy_lane,
        "teamProfile": {
            "ad": ally_ad,
            "ap": ally_ap,
            "tanks": ally_tanks,
            "hardCc": ally_cc,
            "warnings": comp_warnings,
        },
        "enemyThreats": threats,
        "situationalPivots": pivots,
        "recommendations": recommendations.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        "opgg": opgg_data.cloned().unwrap_or(Value::Null),
        "gamePlan": {
            "early": early_plan,
            "mid": mid_plan,
            "winCondition": win_con,
            "focusReminders": focus_reminders,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_game(champ: &str, role: &str, win: bool, gd15: f64) -> GameRecord {
        GameRecord {
            match_id: "NA1_1".into(),
            start: 1_700_000_000_000,
            end: 1_700_001_680_000,
            queue: "ranked_solo".into(),
            remake: false,
            win,
            champion: champ.into(),
            role: Some(role.into()),
            minutes: 28.0,
            kills: 8,
            deaths: 2,
            assists: 6,
            cs_per_min: 7.5,
            gold_per_min: 465.0,
            damage_per_min: 1000.0,
            damage_share: Some(30.0),
            kill_participation: Some(65.0),
            vision_per_min: 0.85,
            control_wards: 2,
            time_dead_pct: 4.5,
            kda: "8/2/6".into(),
            vs: Some("Jinx".into()),
            cs_at_10: Some(74.0),
            cs_diff_at_10: Some(8.0),
            gold_diff_at_10: Some(450.0),
            gold_diff_at_15: Some(gd15),
            xp_diff_at_15: Some(300.0),
            team_gold_diff_at_15: Some(1200.0),
            death_events: None,
        }
    }

    #[test]
    fn combines_mortal_reminder_instead_of_recommending_both_last_whisper_items() {
        let input = DraftInput {
            my_role: "adc".into(),
            my_champion: Some("Lucian".into()),
            enemy_laner: Some("Smolder".into()),
            allies: vec!["Garen".into(), "Viego".into(), "Zed".into(), "Lucian".into(), "Nami".into()],
            enemies: vec!["Aatrox".into(), "Amumu".into(), "Malzahar".into(), "Smolder".into(), "Soraka".into()],
            bans: vec!["Caitlyn".into()],
        };
        let recs = vec![sample_game("Lucian", "adc", true, 900.0)];
        let res = analyze_draft(&input, &recs, &[], None, &HashMap::new(), &[]);
        let pivots = res["situationalPivots"].as_array().unwrap();
        let cats: Vec<&str> = pivots.iter().filter_map(|p| p["category"].as_str()).collect();
        assert!(cats.iter().any(|c| c.contains("Anti-Heal + Armor Pen")));
        assert!(!cats.contains(&"Anti-Tank"));
        assert!(cats.contains(&"CC Survival"));
    }

    #[test]
    fn uses_mastery_and_opgg_counter_signal_in_five_factor_predictions() {
        let input = DraftInput {
            my_role: "adc".into(),
            my_champion: None,
            enemy_laner: Some("Smolder".into()),
            allies: vec!["Garen".into(), "Viego".into(), "Zed".into(), "Nautilus".into()],
            enemies: vec!["Ornn".into(), "Amumu".into(), "Smolder".into()],
            bans: vec!["Lucian".into()],
        };
        let masteries = vec![
            ChampionMastery { champion_id: 145, champion: "Kai'Sa".into(), level: 7, points: 95_000 },
            ChampionMastery { champion_id: 236, champion: "Lucian".into(), level: 7, points: 120_000 },
        ];
        let mut signals = HashMap::new();
        signals.insert(
            "kaisa".into(),
            CandidateMatchupSignal {
                head_to_head_wr: Some(53.4),
                head_to_head_games: 1800,
                lane_advantage: Some("Kai'Sa".into()),
            },
        );
        let res = analyze_draft(&input, &[], &masteries, None, &signals, &[]);
        let list = res["recommendations"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["champion"], "Kai'Sa");
        assert!(list[0]["predictedWinRate"].as_f64().unwrap() > 54.0);
        let factors = list[0]["factors"].as_array().unwrap();
        assert!(factors.len() >= 3);
    }
}
