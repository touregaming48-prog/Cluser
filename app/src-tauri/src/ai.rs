use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Deserialize)]
pub struct AiPromptRequest {
    pub provider: String,
    pub model: String,
    pub api_key: String,
    pub base_url: Option<String>,
    pub prompt: String,
    pub system_prompt: String,
}

#[derive(Debug, Serialize)]
pub struct AiPromptResponse {
    pub text: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(45))
        .build()
}

pub fn call_provider(req: AiPromptRequest) -> Result<AiPromptResponse, String> {
    match req.provider.as_str() {
        "gemini" => call_gemini(req),
        "claude" => call_claude(req),
        "openai" => call_openai_compatible(req, "https://api.openai.com/v1/chat/completions"),
        "deepseek" => call_openai_compatible(req, "https://api.deepseek.com/chat/completions"),
        "mistral" => call_openai_compatible(req, "https://api.mistral.ai/v1/chat/completions"),
        "openrouter" => call_openai_compatible(req, "https://openrouter.ai/api/v1/chat/completions"),
        "ollama" => call_ollama(req),
        other => Err(format!("Unsupported provider: {other}")),
    }
}

fn call_gemini(req: AiPromptRequest) -> Result<AiPromptResponse, String> {
    if req.api_key.trim().is_empty() {
        return Err("Clé API Gemini manquante".into());
    }
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        req.model
    );
    let body = json!({
        "systemInstruction": {
            "parts": [{ "text": req.system_prompt }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": req.prompt }]
        }]
    });

    let resp = http_agent()
        .post(&url)
        .set("x-goog-api-key", req.api_key.trim())
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("Erreur Gemini API: {e}"))?;

    let val: Value = resp.into_json().map_err(|e| format!("JSON Gemini invalide: {e}"))?;
    let text = val
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let input_tokens = val
        .pointer("/usageMetadata/promptTokenCount")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_tokens = val
        .pointer("/usageMetadata/candidatesTokenCount")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total_tokens = val
        .pointer("/usageMetadata/totalTokenCount")
        .and_then(Value::as_u64)
        .unwrap_or(input_tokens + output_tokens);

    Ok(AiPromptResponse {
        text,
        input_tokens,
        output_tokens,
        total_tokens,
    })
}

fn call_claude(req: AiPromptRequest) -> Result<AiPromptResponse, String> {
    if req.api_key.trim().is_empty() {
        return Err("Clé API Anthropic Claude manquante".into());
    }
    let body = json!({
        "model": req.model,
        "max_tokens": 1024,
        "system": req.system_prompt,
        "messages": [{ "role": "user", "content": req.prompt }]
    });

    let resp = http_agent()
        .post("https://api.anthropic.com/v1/messages")
        .set("x-api-key", req.api_key.trim())
        .set("anthropic-version", "2023-06-01")
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("Erreur Claude API: {e}"))?;

    let val: Value = resp.into_json().map_err(|e| format!("JSON Claude invalide: {e}"))?;
    let text = val
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let input_tokens = val
        .pointer("/usage/input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_tokens = val
        .pointer("/usage/output_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);

    Ok(AiPromptResponse {
        text,
        input_tokens,
        output_tokens,
        total_tokens: input_tokens + output_tokens,
    })
}

fn call_openai_compatible(
    req: AiPromptRequest,
    default_url: &str,
) -> Result<AiPromptResponse, String> {
    if req.api_key.trim().is_empty() {
        return Err(format!("Clé API {} manquante", req.provider));
    }
    let url = req
        .base_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_url);

    let body = json!({
        "model": req.model,
        "messages": [
            { "role": "system", "content": req.system_prompt },
            { "role": "user", "content": req.prompt }
        ]
    });

    let resp = http_agent()
        .post(url)
        .set("Authorization", &format!("Bearer {}", req.api_key.trim()))
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("Erreur API {}: {e}", req.provider))?;

    let val: Value = resp.into_json().map_err(|e| format!("JSON invalide: {e}"))?;
    let text = val
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let input_tokens = val
        .pointer("/usage/prompt_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_tokens = val
        .pointer("/usage/completion_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total_tokens = val
        .pointer("/usage/total_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(input_tokens + output_tokens);

    Ok(AiPromptResponse {
        text,
        input_tokens,
        output_tokens,
        total_tokens,
    })
}

fn call_ollama(req: AiPromptRequest) -> Result<AiPromptResponse, String> {
    let base = req
        .base_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("http://127.0.0.1:11434");
    let url = format!("{}/api/chat", base.trim_end_matches('/'));
    let body = json!({
        "model": req.model,
        "stream": false,
        "messages": [
            { "role": "system", "content": req.system_prompt },
            { "role": "user", "content": req.prompt }
        ]
    });

    let resp = http_agent()
        .post(&url)
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("Ollama local injoignable ({url}): {e}"))?;

    let val: Value = resp.into_json().map_err(|e| format!("JSON Ollama invalide: {e}"))?;
    let text = val
        .pointer("/message/content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let input_tokens = val.get("prompt_eval_count").and_then(Value::as_u64).unwrap_or(0);
    let output_tokens = val.get("eval_count").and_then(Value::as_u64).unwrap_or(0);

    Ok(AiPromptResponse {
        text,
        input_tokens,
        output_tokens,
        total_tokens: input_tokens + output_tokens,
    })
}
