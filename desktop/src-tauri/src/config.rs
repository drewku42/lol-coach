use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub fn platform_region(platform: &str) -> Option<&'static str> {
    match platform {
        "na1" | "br1" | "la1" | "la2" => Some("americas"),
        "euw1" | "eun1" | "tr1" | "ru" | "me1" => Some("europe"),
        "kr" | "jp1" => Some("asia"),
        "oc1" | "sg2" | "tw2" | "vn2" => Some("sea"),
        _ => None,
    }
}

pub fn all_platforms() -> &'static [&'static str] {
    &[
        "na1", "br1", "la1", "la2", "euw1", "eun1", "tr1", "ru", "me1", "kr", "jp1", "oc1", "sg2",
        "tw2", "vn2",
    ]
}

pub fn normalize_platform(input: &str) -> Result<Option<String>, String> {
    let p = input.trim().to_lowercase();
    if p.is_empty() {
        return Ok(None);
    }
    let resolved = match p.as_str() {
        "na" => "na1",
        "br" => "br1",
        "lan" => "la1",
        "las" => "la2",
        "euw" => "euw1",
        "eune" => "eun1",
        "tr" => "tr1",
        "jp" => "jp1",
        "oce" | "oc" => "oc1",
        "sg" | "sea" => "sg2",
        "tw" => "tw2",
        "vn" => "vn2",
        "me" => "me1",
        other => other,
    };
    if platform_region(resolved).is_none() {
        return Err(format!(
            "Unknown platform \"{}\". Use one of: {} (aliases like na, euw, eune, kr, oce also work).",
            input,
            all_platforms().join(", ")
        ));
    }
    Ok(Some(resolved.to_string()))
}

pub fn parse_riot_id(input: &str) -> Result<(String, String), String> {
    let s = input.trim();
    let idx = s.rfind('#').ok_or_else(|| {
        format!("Riot ID must look like \"GameName#TAG\" (got \"{}\").", s)
    })?;
    if idx == 0 || idx == s.len() - 1 {
        return Err(format!(
            "Riot ID must look like \"GameName#TAG\" (got \"{}\").",
            s
        ));
    }
    let game_name = s[..idx].trim().to_string();
    let tag_line = s[idx + 1..].trim().to_string();
    if game_name.is_empty() || tag_line.is_empty() {
        return Err(format!(
            "Riot ID must look like \"GameName#TAG\" (got \"{}\").",
            s
        ));
    }
    Ok((game_name, tag_line))
}

pub fn config_path() -> PathBuf {
    if let Ok(p) = std::env::var("LOL_COACH_CONFIG") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("lol-coach").join("config.json");
        }
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".config").join("lol-coach").join("config.json")
}

pub fn cache_dir() -> PathBuf {
    if let Ok(p) = std::env::var("LOL_COACH_CACHE") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("lol-coach");
        }
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".cache").join("lol-coach")
}

fn clean_opt(v: Option<&str>) -> Option<String> {
    let s = v?.trim();
    if s.is_empty() || s.contains("${") {
        None
    } else {
        Some(s.to_string())
    }
}

fn env_clean(name: &str) -> Option<String> {
    std::env::var(name).ok().and_then(|s| clean_opt(Some(&s)))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StoredConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub riot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anthropic_api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimize_to_tray: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_notify: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lcu_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_auto_show: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_layout: Option<String>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub api_key: String,
    pub riot_id: String,
    pub platform: String,
    pub anthropic_api_key: String,
    pub chat_mode: String,
    pub minimize_to_tray: bool,
    pub auto_notify: bool,
    pub lcu_path: String,
    pub flash_key: String,
    pub overlay_enabled: bool,
    pub overlay_auto_show: bool,
    pub overlay_opacity: f64,
    pub overlay_layout: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeSettingsView {
    pub has_api_key: bool,
    pub api_key_preview: String,
    pub api_key_source: String,
    pub riot_id: String,
    pub platform: String,
    pub has_anthropic_key: bool,
    pub anthropic_key_preview: String,
    pub chat_mode: String,
    pub minimize_to_tray: bool,
    pub auto_notify: bool,
    pub lcu_path: String,
    pub flash_key: String,
    pub overlay_enabled: bool,
    pub overlay_auto_show: bool,
    pub overlay_opacity: f64,
    pub overlay_layout: String,
    pub config_file: String,
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsUpdate {
    pub api_key: Option<String>,
    pub clear_api_key: Option<bool>,
    pub riot_id: Option<String>,
    pub platform: Option<String>,
    pub anthropic_api_key: Option<String>,
    pub clear_anthropic_key: Option<bool>,
    pub chat_mode: Option<String>,
    pub minimize_to_tray: Option<bool>,
    pub auto_notify: Option<bool>,
    pub lcu_path: Option<String>,
    pub flash_key: Option<String>,
    pub overlay_enabled: Option<bool>,
    pub overlay_auto_show: Option<bool>,
    pub overlay_opacity: Option<f64>,
    pub overlay_layout: Option<String>,
}

pub fn read_stored_config() -> StoredConfig {
    let path = config_path();
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn load_config() -> RuntimeConfig {
    let file = read_stored_config();
    let api_key = clean_opt(file.api_key.as_deref())
        .or_else(|| env_clean("RIOT_API_KEY"))
        .unwrap_or_default();
    let riot_id = clean_opt(file.riot_id.as_deref())
        .or_else(|| env_clean("LOL_RIOT_ID"))
        .unwrap_or_default();
    let raw_platform = clean_opt(file.platform.as_deref())
        .or_else(|| env_clean("LOL_PLATFORM"))
        .unwrap_or_else(|| "na1".to_string());
    let platform = normalize_platform(&raw_platform)
        .ok()
        .flatten()
        .unwrap_or_else(|| "na1".to_string());
    let anthropic_api_key = clean_opt(file.anthropic_api_key.as_deref())
        .or_else(|| env_clean("LOL_COACH_ANTHROPIC_API_KEY"))
        .unwrap_or_default();
    let chat_mode = clean_opt(file.chat_mode.as_deref()).unwrap_or_else(|| "auto".to_string());
    let flash_key = match file.flash_key.as_deref() {
        Some("D") | Some("d") => "D".to_string(),
        _ => "F".to_string(),
    };

    RuntimeConfig {
        api_key,
        riot_id,
        platform,
        anthropic_api_key,
        chat_mode,
        minimize_to_tray: file.minimize_to_tray.unwrap_or(true),
        auto_notify: file.auto_notify.unwrap_or(true),
        lcu_path: file.lcu_path.unwrap_or_default(),
        flash_key,
        overlay_enabled: file.overlay_enabled.unwrap_or(true),
        overlay_auto_show: file.overlay_auto_show.unwrap_or(true),
        overlay_opacity: file.overlay_opacity.unwrap_or(0.78).clamp(0.45, 0.96),
        overlay_layout: clean_opt(file.overlay_layout.as_deref()).unwrap_or_else(|| "pill".to_string()),
    }
}

fn mask_key(key: &str) -> String {
    let k = key.trim();
    if k.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = k.chars().collect();
    if chars.len() <= 10 {
        return "••••••••".to_string();
    }
    let head: String = chars[..6].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{}••••{}", head, tail)
}

pub fn safe_settings_view() -> SafeSettingsView {
    let file = read_stored_config();
    let cfg = load_config();
    let api_key_source = if clean_opt(file.api_key.as_deref()).is_some() {
        "config".to_string()
    } else if env_clean("RIOT_API_KEY").is_some() {
        "environment".to_string()
    } else {
        "none".to_string()
    };
    SafeSettingsView {
        has_api_key: !cfg.api_key.is_empty(),
        api_key_preview: mask_key(&cfg.api_key),
        api_key_source,
        riot_id: cfg.riot_id,
        platform: cfg.platform,
        has_anthropic_key: !cfg.anthropic_api_key.is_empty(),
        anthropic_key_preview: mask_key(&cfg.anthropic_api_key),
        chat_mode: cfg.chat_mode,
        minimize_to_tray: cfg.minimize_to_tray,
        auto_notify: cfg.auto_notify,
        lcu_path: cfg.lcu_path,
        flash_key: cfg.flash_key,
        overlay_enabled: cfg.overlay_enabled,
        overlay_auto_show: cfg.overlay_auto_show,
        overlay_opacity: cfg.overlay_opacity,
        overlay_layout: cfg.overlay_layout,
        config_file: config_path().to_string_lossy().to_string(),
        platforms: all_platforms().iter().map(|s| s.to_string()).collect(),
    }
}

pub fn save_settings(update: SettingsUpdate) -> Result<SafeSettingsView, String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config directory: {e}"))?;
    }

    let mut obj: Map<String, Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    if update.clear_api_key.unwrap_or(false) {
        obj.remove("apiKey");
    } else if let Some(key) = update.api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            obj.insert("apiKey".to_string(), Value::String(trimmed.to_string()));
        }
    }

    if let Some(riot_id) = update.riot_id {
        let trimmed = riot_id.trim();
        if !trimmed.is_empty() {
            parse_riot_id(trimmed)?;
            obj.insert("riotId".to_string(), Value::String(trimmed.to_string()));
        }
    }

    if let Some(platform) = update.platform {
        if let Some(norm) = normalize_platform(&platform)? {
            obj.insert("platform".to_string(), Value::String(norm));
        }
    }

    if update.clear_anthropic_key.unwrap_or(false) {
        obj.remove("anthropicApiKey");
    } else if let Some(key) = update.anthropic_api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            obj.insert(
                "anthropicApiKey".to_string(),
                Value::String(trimmed.to_string()),
            );
        }
    }

    if let Some(mode) = update.chat_mode {
        if matches!(mode.as_str(), "auto" | "claude_cli" | "anthropic_api") {
            obj.insert("chatMode".to_string(), Value::String(mode));
        }
    }

    if let Some(v) = update.minimize_to_tray {
        obj.insert("minimizeToTray".to_string(), Value::Bool(v));
    }
    if let Some(v) = update.auto_notify {
        obj.insert("autoNotify".to_string(), Value::Bool(v));
    }
    if let Some(fk) = update.flash_key {
        let normalized = if fk.trim().eq_ignore_ascii_case("D") { "D" } else { "F" };
        obj.insert("flashKey".to_string(), Value::String(normalized.to_string()));
    }
    if let Some(v) = update.overlay_enabled {
        obj.insert("overlayEnabled".to_string(), Value::Bool(v));
    }
    if let Some(v) = update.overlay_auto_show {
        obj.insert("overlayAutoShow".to_string(), Value::Bool(v));
    }
    if let Some(op) = update.overlay_opacity {
        if op.is_finite() {
            let clamped = (op.clamp(0.45, 0.96) * 100.0).round() / 100.0;
            obj.insert("overlayOpacity".to_string(), Value::from(clamped));
        }
    }
    if let Some(layout) = update.overlay_layout {
        let trimmed = layout.trim().to_lowercase();
        if !trimmed.is_empty() {
            obj.insert("overlayLayout".to_string(), Value::String(trimmed));
        }
    }
    if let Some(lcu) = update.lcu_path {
        let trimmed = lcu.trim();
        if trimmed.is_empty() {
            obj.remove("lcuPath");
        } else {
            obj.insert("lcuPath".to_string(), Value::String(trimmed.to_string()));
        }
    }

    let serialized = serde_json::to_string_pretty(&Value::Object(obj))
        .map_err(|e| format!("Failed to serialize config: {e}"))?
        + "\n";
    fs::write(&path, serialized).map_err(|e| format!("Failed to write config: {e}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }

    Ok(safe_settings_view())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_platform_aliases() {
        assert_eq!(normalize_platform("na").unwrap().as_deref(), Some("na1"));
        assert_eq!(normalize_platform("EUW").unwrap().as_deref(), Some("euw1"));
        assert_eq!(normalize_platform("oce").unwrap().as_deref(), Some("oc1"));
        assert_eq!(normalize_platform("kr").unwrap().as_deref(), Some("kr"));
        assert!(normalize_platform("mars").is_err());
    }

    #[test]
    fn parses_riot_id() {
        let (name, tag) = parse_riot_id("Baja#42069").unwrap();
        assert_eq!(name, "Baja");
        assert_eq!(tag, "42069");
        assert!(parse_riot_id("NoTag").is_err());
        assert!(parse_riot_id("#TAG").is_err());
        assert!(parse_riot_id("Name#").is_err());
    }

    #[test]
    fn masks_keys_safely() {
        assert_eq!(mask_key("RGAPI-12345678-abcd-ef00"), "RGAPI-••••ef00");
        assert_eq!(mask_key("short"), "••••••••");
        assert_eq!(mask_key(""), "");
    }
}
