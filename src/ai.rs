use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const MAX_CONTEXT: usize = 40;

const SYSTEM_PROMPT: &str = "You are a concise desktop assistant. Reply in plain text, no markdown headings. Reply in the language the user writes in.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Gemini,
    OpenRouter,
    AgentRouter,
    OpenAi,
    Claude,
    DeepSeek,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Provider::Gemini => "Gemini",
            Provider::OpenRouter => "OpenRouter",
            Provider::AgentRouter => "AgentRouter",
            Provider::OpenAi => "OpenAI",
            Provider::Claude => "Claude",
            Provider::DeepSeek => "DeepSeek",
        }
    }

    pub fn next(self) -> Provider {
        match self {
            Provider::Gemini => Provider::OpenRouter,
            Provider::OpenRouter => Provider::AgentRouter,
            Provider::AgentRouter => Provider::OpenAi,
            Provider::OpenAi => Provider::Claude,
            Provider::Claude => Provider::DeepSeek,
            Provider::DeepSeek => Provider::Gemini,
        }
    }

    pub const ALL: [Provider; 6] = [
        Provider::Gemini,
        Provider::OpenRouter,
        Provider::AgentRouter,
        Provider::OpenAi,
        Provider::Claude,
        Provider::DeepSeek,
    ];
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

fn trim_context(messages: &[ChatMessage]) -> &[ChatMessage] {
    let start = messages.len().saturating_sub(MAX_CONTEXT);
    let mut slice = &messages[start..];
    while matches!(slice.first(), Some(message) if message.role == Role::Assistant) {
        slice = &slice[1..];
    }
    slice
}

fn map_error(label: &str, model: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(code) => match code {
            400 => format!("{label} rejected the request (400)."),
            401 | 403 => format!("Invalid {label} API key. Check Settings."),
            404 => format!("Model '{model}' was not found."),
            429 => format!("{label} rate limit reached. Try again in a minute."),
            _ => format!("{label} error {code}."),
        },
        other => format!("{label} request failed: {other}"),
    }
}

fn ask_openai_compatible(
    label: &str,
    base_url: &str,
    api_key: &str,
    model: &str,
    messages: &[ChatMessage],
    agentrouter: bool,
) -> Result<String, String> {
    let mut payload_messages = Vec::with_capacity(messages.len() + 1);
    payload_messages.push(json!({
        "role": "system",
        "content": SYSTEM_PROMPT,
    }));
    for message in messages {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        payload_messages.push(json!({
            "role": role,
            "content": message.text,
        }));
    }

    let body = json!({
        "model": model,
        "temperature": 0.2,
        "messages": payload_messages,
    });

    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let mut request = ureq::post(url.as_str())
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {api_key}"));
    if agentrouter {
        request = request.header("user-agent", "claude-cli/2.0.0 (external, cli)");
    }

    let mut response = request
        .send_json(&body)
        .map_err(|err| map_error(label, model, err))?;
    let value: Value = response
        .body_mut()
        .read_json()
        .map_err(|err| map_error(label, model, err))?;

    let content = &value["choices"][0]["message"]["content"];
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    };

    let answer = text.trim();
    if answer.is_empty() {
        Err(format!("{label} returned an empty answer."))
    } else {
        Ok(answer.to_string())
    }
}

fn ask_claude(api_key: &str, model: &str, messages: &[ChatMessage]) -> Result<String, String> {
    let payload_messages: Vec<Value> = messages
        .iter()
        .map(|message| {
            let role = match message.role {
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            json!({
                "role": role,
                "content": message.text,
            })
        })
        .collect();

    let body = json!({
        "model": model,
        "max_tokens": 4096,
        "system": SYSTEM_PROMPT,
        "messages": payload_messages,
    });

    let mut response = ureq::post("https://api.anthropic.com/v1/messages")
        .header("content-type", "application/json")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .send_json(&body)
        .map_err(|err| map_error("Claude", model, err))?;
    let value: Value = response
        .body_mut()
        .read_json()
        .map_err(|err| map_error("Claude", model, err))?;

    let mut text = String::new();
    if let Some(blocks) = value["content"].as_array() {
        for block in blocks {
            let is_text = block.get("type").and_then(Value::as_str) == Some("text");
            if is_text {
                if let Some(part) = block.get("text").and_then(Value::as_str) {
                    text.push_str(part);
                }
            }
        }
    }

    let answer = text.trim();
    if answer.is_empty() {
        Err("Claude returned an empty answer.".to_string())
    } else {
        Ok(answer.to_string())
    }
}

pub fn ask(
    provider: Provider,
    api_key: &str,
    model: &str,
    messages: &[ChatMessage],
) -> Result<String, String> {
    let context = trim_context(messages);

    if provider != Provider::Gemini && api_key.trim().is_empty() {
        return Err(format!(
            "No API key set for {}. Add one in Settings.",
            provider.label()
        ));
    }

    let key = api_key.trim();
    match provider {
        Provider::Gemini => crate::gemini::ask(api_key, model, context),
        Provider::OpenRouter => ask_openai_compatible(
            provider.label(),
            "https://openrouter.ai/api/v1",
            key,
            model,
            context,
            false,
        ),
        Provider::AgentRouter => ask_openai_compatible(
            provider.label(),
            "https://agentrouter.org/v1",
            key,
            model,
            context,
            true,
        ),
        Provider::OpenAi => ask_openai_compatible(
            provider.label(),
            "https://api.openai.com/v1",
            key,
            model,
            context,
            false,
        ),
        Provider::DeepSeek => ask_openai_compatible(
            provider.label(),
            "https://api.deepseek.com/v1",
            key,
            model,
            context,
            false,
        ),
        Provider::Claude => ask_claude(key, model, context),
    }
}
