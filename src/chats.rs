//! Saved AI conversations, stored in `%APPDATA%\WindRun\chats.json`.

use crate::ai::{ChatMessage, Provider, Role};
use serde::{Deserialize, Serialize};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Chat {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub provider: Provider,
    #[serde(default)]
    pub updated: u64,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
}

#[derive(Default, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    chats: Vec<Chat>,
}

/// Maximum number of chats kept on disk; the oldest are dropped.
const MAX_CHATS: usize = 200;

pub fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

impl Chat {
    pub fn new(provider: Provider, question: &str) -> Self {
        let now = now_millis();
        Self {
            id: now,
            title: make_title(question),
            provider,
            updated: now,
            messages: vec![ChatMessage { role: Role::User, text: question.to_string() }],
        }
    }

    /// The whole conversation as plain text, for "copy chat".
    pub fn as_text(&self, you: &str) -> String {
        let mut out = String::new();
        for message in &self.messages {
            let who = match message.role {
                Role::User => you,
                Role::Assistant => self.provider.label(),
            };
            out.push_str(who);
            out.push_str(":\n");
            out.push_str(&message.text);
            out.push_str("\n\n");
        }
        out.trim_end().to_string()
    }
}

fn make_title(question: &str) -> String {
    let line = question.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut title: String = line.chars().take(60).collect();
    if line.chars().count() > 60 {
        title.push('…');
    }
    title
}

/// Newest first.
pub fn load() -> Vec<Chat> {
    let Ok(text) = fs::read_to_string(crate::config::chats_path()) else { return Vec::new() };
    let mut chats = serde_json::from_str::<Store>(&text).map(|s| s.chats).unwrap_or_default();
    chats.sort_by(|a, b| b.updated.cmp(&a.updated));
    chats
}

pub fn save(chats: &[Chat]) {
    let dir = crate::config::roaming_dir();
    let _ = fs::create_dir_all(&dir);
    let keep = &chats[..chats.len().min(MAX_CHATS)];
    let store = serde_json::json!({ "chats": keep });
    if let Ok(text) = serde_json::to_string_pretty(&store) {
        let _ = fs::write(crate::config::chats_path(), text);
    }
}
