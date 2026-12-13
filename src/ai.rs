//! Provider-neutral chat types and the single entry point the UI calls.
//!
//! Only Gemini is implemented. To add OpenRouter, DeepSeek or ChatGPT: write a
//! module next to `gemini.rs` with `ask(api_key, model, &[ChatMessage])`, add its
//! key/model fields to `Config`, and replace the matching "not available yet"
//! arm in `ask` below. The UI and the stored chats do not need to change.

use serde::{Deserialize, Serialize};

/// How many of the latest messages are sent as context with every request.
pub const MAX_CONTEXT: usize = 40;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Gemini,
    OpenRouter,
    DeepSeek,
    OpenAi,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Provider::Gemini => "Gemini",
            Provider::OpenRouter => "OpenRouter",
            Provider::DeepSeek => "DeepSeek",
            Provider::OpenAi => "ChatGPT",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub text: String,
}

/// Blocking request; always call it from a worker thread.
/// `messages` is the whole conversation so far, ending with the new user message.
pub fn ask(
    provider: Provider,
    api_key: &str,
    model: &str,
    messages: &[ChatMessage],
) -> Result<String, String> {
    let start = messages.len().saturating_sub(MAX_CONTEXT);
    let mut context = &messages[start..];
    // Providers expect the conversation to open with a user turn.
    while context.first().map(|m| m.role == Role::Assistant).unwrap_or(false) {
        context = &context[1..];
    }
    match provider {
        Provider::Gemini => crate::gemini::ask(api_key, model, context),
        Provider::OpenRouter | Provider::DeepSeek | Provider::OpenAi => {
            Err(format!("{} is not available yet.", provider.label()))
        }
    }
}
