use crate::models::{AiConfig, AiProviderKind};
use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use std::time::Duration;

fn http_client(timeout_secs: u64) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .context("failed to build AI HTTP client")
}

/// Discovers locally installed models from an Ollama server (`/api/tags`).
pub async fn detect_ollama_models(base_url: &str) -> Result<Vec<String>> {
    let base = base_url.trim().trim_end_matches('/');
    let root = base.strip_suffix("/v1").unwrap_or(base);
    let client = http_client(5)?;
    let resp = client
        .get(format!("{root}/api/tags"))
        .send()
        .await
        .context("Ollama is not reachable")?;
    if !resp.status().is_success() {
        return Err(anyhow!("Ollama /api/tags HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await?;
    let models = val
        .get("models")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("name").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Ok(models)
}

pub async fn generate_text(config: &AiConfig, system: &str, prompt: &str) -> Result<String> {
    match config.provider {
        AiProviderKind::FreeKeyless => Err(anyhow!("No LLM provider configured")),
        AiProviderKind::Ollama => {
            let base = config.base_url.trim().trim_end_matches('/');
            let endpoint = if base.ends_with("/v1") {
                format!("{base}/chat/completions")
            } else {
                format!("{base}/v1/chat/completions")
            };
            call_openai_compat(&endpoint, &config.model, "", system, prompt).await
        }
        AiProviderKind::OpenAiCompatible => {
            let base = config.base_url.trim().trim_end_matches('/');
            let endpoint = if base.ends_with("/chat/completions") {
                base.to_string()
            } else {
                format!("{base}/chat/completions")
            };
            call_openai_compat(&endpoint, &config.model, &config.api_key, system, prompt).await
        }
        AiProviderKind::Gemini => call_gemini(&config.model, &config.api_key, system, prompt).await,
    }
}

async fn call_openai_compat(
    endpoint: &str,
    model: &str,
    api_key: &str,
    system: &str,
    prompt: &str,
) -> Result<String> {
    let client = http_client(45)?;
    let mut req = client.post(endpoint).json(&json!({
        "model": if model.trim().is_empty() { "llama3.2" } else { model.trim() },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": prompt }
        ],
        "temperature": 0.4,
    }));
    if !api_key.trim().is_empty() {
        req = req.header("Authorization", format!("Bearer {}", api_key.trim()));
    }
    let resp = req.send().await.context("LLM endpoint request failed")?;
    let status = resp.status();
    if !status.is_success() {
        let txt = resp.text().await.unwrap_or_default();
        let snip: String = txt.chars().take(180).collect();
        return Err(anyhow!("LLM HTTP {status}: {snip}"));
    }
    let val: Value = resp.json().await?;
    val.get("choices")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("LLM response missing content"))
}

async fn call_gemini(model: &str, api_key: &str, system: &str, prompt: &str) -> Result<String> {
    if api_key.trim().is_empty() {
        return Err(anyhow!("Gemini API key is empty"));
    }
    let m = if model.trim().is_empty() {
        "gemini-2.0-flash"
    } else {
        model.trim()
    };
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{m}:generateContent?key={}",
        url::form_urlencoded::byte_serialize(api_key.trim().as_bytes()).collect::<String>()
    );
    let client = http_client(45)?;
    let resp = client
        .post(url)
        .json(&json!({
            "systemInstruction": { "parts": [{ "text": system }] },
            "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
            "generationConfig": { "temperature": 0.4 }
        }))
        .send()
        .await
        .context("Gemini API request failed")?;
    let status = resp.status();
    if !status.is_success() {
        let txt = resp.text().await.unwrap_or_default();
        let snip: String = txt.chars().take(180).collect();
        return Err(anyhow!("Gemini HTTP {status}: {snip}"));
    }
    let val: Value = resp.json().await?;
    val.get("candidates")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|c| c.get("content"))
        .and_then(|c| c.get("parts"))
        .and_then(Value::as_array)
        .and_then(|p| p.first())
        .and_then(|p| p.get("text"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Gemini response missing text"))
}

pub async fn test_connection(config: &AiConfig) -> Result<String> {
    match config.provider {
        AiProviderKind::FreeKeyless => Ok("Wikipedia + MusicBrainz + Genius Ready".into()),
        AiProviderKind::Ollama => {
            let models = detect_ollama_models(&config.base_url).await?;
            if models.is_empty() {
                Ok("Ollama reachable (no models pulled yet)".into())
            } else {
                Ok(format!("Ollama OK · {}", models.join(", ")))
            }
        }
        _ => {
            let reply = generate_text(config, "Reply with OK.", "Say OK").await?;
            Ok(format!(
                "Connected: {}",
                reply.trim().chars().take(40).collect::<String>()
            ))
        }
    }
}

/// Strips optional ```json ... ``` markdown code fences and returns the first JSON object.
pub fn extract_json_object(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    Some(trimmed[start..=end].to_string())
}
