use crate::ai::{ChatMessage, Role};
use serde_json::json;

pub fn ask(api_key: &str, model: &str, messages: &[ChatMessage]) -> Result<String, String> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
        model, api_key
    );
    let contents: Vec<serde_json::Value> = messages
        .iter()
        .map(|message| {
            json!({
                "role": match message.role {
                    Role::User => "user",
                    Role::Assistant => "model",
                },
                "parts": [{ "text": message.text }]
            })
        })
        .collect();
    let body = json!({
        "systemInstruction": {
            "parts": [{ "text": "You are a concise desktop assistant. Reply in plain text, no markdown headings. Reply in the language the user writes in." }]
        },
        "contents": contents,
        "generationConfig": { "temperature": 0.2 }
    });

    let result = ureq::post(&url)
        .header("content-type", "application/json")
        .send_json(&body);
    let response = match result {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(code)) => {
            return Err(match code {
                400 => "Gemini rejected the request (400).".to_string(),
                401 | 403 => "Invalid Gemini API key. Check Essentials > Settings.".to_string(),
                404 => format!("Model '{model}' was not found."),
                429 => "Gemini rate limit reached. Try again in a minute.".to_string(),
                _ => format!("Gemini error {code}."),
            });
        }
        Err(error) => return Err(format!("Gemini request failed: {error}")),
    };

    let value: serde_json::Value = response
        .into_body()
        .read_json()
        .map_err(|error| format!("Bad Gemini response: {error}"))?;

    if let Some(reason) = value
        .pointer("/promptFeedback/blockReason")
        .and_then(|value| value.as_str())
    {
        return Err(format!("Gemini blocked the prompt ({reason})."));
    }

    let mut answer = String::new();
    if let Some(parts) = value
        .pointer("/candidates/0/content/parts")
        .and_then(|value| value.as_array())
    {
        for part in parts {
            if let Some(text) = part.get("text").and_then(|value| value.as_str()) {
                answer.push_str(text);
            }
        }
    }
    if answer.trim().is_empty() {
        Err("Gemini returned an empty answer.".to_string())
    } else {
        Ok(answer.trim().to_string())
    }
}
