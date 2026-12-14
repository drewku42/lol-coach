// Dual-mode AI Coach chat streaming over Tauri events:
// 1. Local Claude Code CLI (`claude -p --output-format stream-json`), reusing the user's Claude login.
// 2. Direct Anthropic Messages API using an optional user-provided Anthropic API key (no CLI needed).
use crate::config::load_config;
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

const SYSTEM_PROMPT: &str = "You are the League of Legends coach inside the lol-coach desktop app, talking with the player in a side panel next to their dashboard and visual game reviews. Ground everything in the player's real match data, plan (rank goal, focuses, scorecards), and current-patch matchup info. Keep replies concise, direct, and actionable: short paragraphs or bullets with specific timestamps and numbers. Never ask the user to paste API keys into chat.";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatStreamEvent {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_changed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn tool_label(name: &str) -> String {
    match name {
        "get_coaching_plan" => "Reading your plan".into(),
        "get_player_profile" => "Looking up your profile".into(),
        "get_match_history" => "Loading recent games".into(),
        "get_match_detail" => "Reading a game".into(),
        "get_match_timeline" => "Reading a game timeline".into(),
        "analyze_habits" => "Analyzing your habits".into(),
        "set_rank_goal" => "Setting your rank goal".into(),
        "set_focus" => "Adding a focus".into(),
        "update_focus" => "Updating a focus".into(),
        "get_live_game" => "Checking for a live game".into(),
        "lol_get_champion_analysis" => "Checking champion data on OP.GG".into(),
        "lol_get_lane_matchup_guide" => "Checking the matchup on OP.GG".into(),
        "lol_list_lane_meta_champions" => "Checking the tier list on OP.GG".into(),
        "Skill" => "Loading coaching notes".into(),
        other => format!("Using {other}"),
    }
}

pub async fn run_chat<F>(
    message: String,
    session_id: Option<String>,
    context_summary: String,
    history: Vec<ChatMessage>,
    mut emit: F,
) where
    F: FnMut(ChatStreamEvent) + Send + 'static,
{
    let cfg = load_config();
    let use_api = match cfg.chat_mode.as_str() {
        "anthropic_api" => true,
        "claude_cli" => false,
        _ => !cfg.anthropic_api_key.is_empty(),
    };

    if use_api {
        if cfg.anthropic_api_key.is_empty() {
            emit(ChatStreamEvent {
                kind: "done".into(),
                delta: None,
                label: None,
                session_id: None,
                plan_changed: Some(false),
                error: Some("Chat mode is set to Anthropic API, but no Anthropic API key is saved in Settings.".into()),
            });
            return;
        }
        run_anthropic_api(&cfg.anthropic_api_key, &message, &context_summary, history, emit).await;
    } else {
        run_claude_cli(&message, session_id, &context_summary, emit).await;
    }
}

async fn run_claude_cli<F>(
    message: &str,
    session_id: Option<String>,
    context_summary: &str,
    mut emit: F,
) where
    F: FnMut(ChatStreamEvent),
{
    let bin = std::env::var("LOL_COACH_CLAUDE_BIN").unwrap_or_else(|_| "claude".to_string());
    let model = std::env::var("LOL_COACH_CHAT_MODEL").unwrap_or_else(|_| "sonnet".to_string());
    let full_prompt = if context_summary.is_empty() {
        message.to_string()
    } else {
        format!("[Desktop app live context:\n{context_summary}]\n\nPlayer question: {message}")
    };

    let mut args = vec![
        "-p".to_string(),
        full_prompt,
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--verbose".to_string(),
        "--include-partial-messages".to_string(),
        "--append-system-prompt".to_string(),
        SYSTEM_PROMPT.to_string(),
        "--model".to_string(),
        model,
        "--disallowedTools".to_string(),
        "Bash,Edit,Write,NotebookEdit,Read,Glob,Grep,WebFetch,WebSearch,Agent,Task".to_string(),
    ];
    if let Some(ref sid) = session_id {
        if !sid.is_empty() {
            args.push("--resume".to_string());
            args.push(sid.clone());
        }
    }

    let mut cmd = Command::new(&bin);
    cmd.args(&args)
        .env_remove("ANTHROPIC_API_KEY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let msg = if err.kind() == std::io::ErrorKind::NotFound {
                "Coach chat needs either Claude Code (`claude`) installed & logged in, or an Anthropic API key saved in Settings. All dashboard, timeline, and OP.GG features work without it.".to_string()
            } else {
                format!("Could not start Claude Code: {err}")
            };
            emit(ChatStreamEvent {
                kind: "done".into(),
                delta: None,
                label: None,
                session_id: None,
                plan_changed: Some(false),
                error: Some(msg),
            });
            return;
        }
    };

    let Some(stdout) = child.stdout.take() else { return };
    let mut reader = BufReader::new(stdout).lines();
    let mut sid_out = session_id;
    let mut plan_changed = false;
    let mut saw_text = false;
    let mut finished = false;

    while let Ok(Some(line)) = reader.next_line().await {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(s) = msg["session_id"].as_str() {
            sid_out = Some(s.to_string());
        }
        match msg["type"].as_str().unwrap_or("") {
            "stream_event" => {
                let ev = &msg["event"];
                match ev["type"].as_str().unwrap_or("") {
                    "content_block_delta" => {
                        if ev["delta"]["type"].as_str() == Some("text_delta") {
                            if let Some(t) = ev["delta"]["text"].as_str() {
                                if !t.is_empty() {
                                    saw_text = true;
                                    emit(ChatStreamEvent {
                                        kind: "text".into(),
                                        delta: Some(t.to_string()),
                                        label: None,
                                        session_id: None,
                                        plan_changed: None,
                                        error: None,
                                    });
                                }
                            }
                        }
                    }
                    "content_block_start" => {
                        if ev["content_block"]["type"].as_str() == Some("tool_use") {
                            let name = ev["content_block"]["name"]
                                .as_str()
                                .unwrap_or("")
                                .split("__")
                                .last()
                                .unwrap_or("");
                            if matches!(name, "set_rank_goal" | "set_focus" | "update_focus") {
                                plan_changed = true;
                            }
                            if name != "ToolSearch" && !name.is_empty() {
                                emit(ChatStreamEvent {
                                    kind: "tool".into(),
                                    delta: None,
                                    label: Some(tool_label(name)),
                                    session_id: None,
                                    plan_changed: None,
                                    error: None,
                                });
                            }
                        }
                    }
                    "message_start" if saw_text => {
                        emit(ChatStreamEvent {
                            kind: "text".into(),
                            delta: Some("\n\n".into()),
                            label: None,
                            session_id: None,
                            plan_changed: None,
                            error: None,
                        });
                    }
                    _ => {}
                }
            }
            "result" if !finished => {
                finished = true;
                let is_err = msg["is_error"].as_bool().unwrap_or(false)
                    || msg["subtype"].as_str().map_or(false, |s| s != "success");
                if !is_err && !saw_text {
                    if let Some(res) = msg["result"].as_str() {
                        emit(ChatStreamEvent {
                            kind: "text".into(),
                            delta: Some(res.to_string()),
                            label: None,
                            session_id: None,
                            plan_changed: None,
                            error: None,
                        });
                    }
                }
                emit(ChatStreamEvent {
                    kind: "done".into(),
                    delta: None,
                    label: None,
                    session_id: sid_out.clone(),
                    plan_changed: Some(plan_changed),
                    error: if is_err {
                        Some(
                            msg["result"]
                                .as_str()
                                .or_else(|| msg["subtype"].as_str())
                                .unwrap_or("The coach could not finish that reply.")
                                .to_string(),
                        )
                    } else {
                        None
                    },
                });
            }
            _ => {}
        }
    }

    let status = child.wait().await.ok();
    if !finished {
        let ok = status.map(|s| s.success()).unwrap_or(false);
        emit(ChatStreamEvent {
            kind: "done".into(),
            delta: None,
            label: None,
            session_id: sid_out,
            plan_changed: Some(plan_changed),
            error: if ok {
                None
            } else {
                Some("Claude Code exited with an error. Check your Claude login or add an Anthropic API key in Settings.".into())
            },
        });
    }
}

async fn run_anthropic_api<F>(
    api_key: &str,
    message: &str,
    context_summary: &str,
    history: Vec<ChatMessage>,
    mut emit: F,
) where
    F: FnMut(ChatStreamEvent),
{
    let client = Client::new();
    let model = std::env::var("LOL_COACH_ANTHROPIC_MODEL")
        .unwrap_or_else(|_| "claude-sonnet-4-5".to_string());

    let system = if context_summary.is_empty() {
        SYSTEM_PROMPT.to_string()
    } else {
        format!("{SYSTEM_PROMPT}\n\nCurrent player & match context from lol-coach:\n{context_summary}")
    };

    let mut messages: Vec<Value> = history
        .into_iter()
        .filter(|m| matches!(m.role.as_str(), "user" | "assistant") && !m.content.trim().is_empty())
        .map(|m| json!({ "role": m.role, "content": m.content }))
        .collect();
    messages.push(json!({ "role": "user", "content": message }));

    let resp = match client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&json!({
            "model": model,
            "max_tokens": 1024,
            "stream": true,
            "system": system,
            "messages": messages,
        }))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            emit(ChatStreamEvent {
                kind: "done".into(),
                delta: None,
                label: None,
                session_id: None,
                plan_changed: Some(false),
                error: Some(format!("Network error calling Anthropic API: {e}")),
            });
            return;
        }
    };

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        emit(ChatStreamEvent {
            kind: "done".into(),
            delta: None,
            label: None,
            session_id: None,
            plan_changed: Some(false),
            error: Some(format!(
                "Anthropic API error ({code}): {}",
                &body[..body.len().min(200)]
            )),
        });
        return;
    }

    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    while let Some(chunk) = stream.next().await {
        let Ok(bytes) = chunk else { break };
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].trim().to_string();
            buf.drain(..=pos);
            if let Some(data) = line.strip_prefix("data: ") {
                if let Ok(ev) = serde_json::from_str::<Value>(data) {
                    if ev["type"].as_str() == Some("content_block_delta")
                        && ev["delta"]["type"].as_str() == Some("text_delta")
                    {
                        if let Some(t) = ev["delta"]["text"].as_str() {
                            emit(ChatStreamEvent {
                                kind: "text".into(),
                                delta: Some(t.to_string()),
                                label: None,
                                session_id: None,
                                plan_changed: None,
                                error: None,
                            });
                        }
                    }
                }
            }
        }
    }

    emit(ChatStreamEvent {
        kind: "done".into(),
        delta: None,
        label: None,
        session_id: None,
        plan_changed: Some(false),
        error: None,
    });
}
