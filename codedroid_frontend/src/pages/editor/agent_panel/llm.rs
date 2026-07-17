use serde::{Deserialize, Serialize};
use crate::models::Settings;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ChatMessage {
    pub role: String, // "user", "assistant", "system"
    pub content: String,
}

pub async fn call_llm(
    _project_path: &str,
    settings: &Settings,
    messages: Vec<ChatMessage>
) -> Result<String, String> {
    let url = if settings.ai_endpoint.contains("/api/v1/chat") {
        settings.ai_endpoint.clone()
    } else if settings.ai_endpoint.ends_with("/chat/completions") {
        settings.ai_endpoint.clone()
    } else {
        format!("{}/chat/completions", settings.ai_endpoint.trim_end_matches('/'))
    };

    let is_native_lm = url.contains("/api/v1/chat") && !url.contains("openrouter.ai") && settings.ai_provider != "openrouter";
    let body = if is_native_lm {
        let system_prompt = messages.iter().find(|m| m.role == "system").map(|m| m.content.clone()).unwrap_or_default();
        
        let mut conversation_text = String::new();
        let mut first_system = true;
        for msg in &messages {
            if msg.role == "system" {
                if first_system {
                    first_system = false;
                    continue;
                }
                conversation_text.push_str(&format!("System (Tool Output):\n{}\n\n", msg.content));
            } else {
                let role_name = match msg.role.as_str() {
                    "user" => "User",
                    "assistant" => "Assistant",
                    _ => "User",
                };
                conversation_text.push_str(&format!("{}:\n{}\n\n", role_name, msg.content));
            }
        }

        let input = if conversation_text.is_empty() {
            messages.last().map(|m| m.content.clone()).unwrap_or_default()
        } else {
            conversation_text
        };

        serde_json::json!({
            "model": settings.ai_model,
            "system_prompt": system_prompt,
            "input": input
        })
    } else {
        serde_json::json!({
            "model": settings.ai_model,
            "messages": messages,
            "temperature": 0.2
        })
    };

    // ponytail: direct client-side fetch. Ceiling: subject to CORS restrictions on custom self-hosted endpoints. Upgrade path: add a proxy endpoint in codedroid_api backend.
    let mut req = gloo_net::http::Request::post(&url)
        .header("Content-Type", "application/json");

    if !settings.ai_api_key.is_empty() {
        req = req.header("Authorization", &format!("Bearer {}", settings.ai_api_key));
    }

    let resp = req.json(&body)
        .map_err(|e| format!("Failed to serialize request body: {}", e))?
        .send()
        .await
        .map_err(|e| format!("Network error calling LLM API: {}", e))?;

    if !resp.ok() {
        let err_text = resp.text().await.unwrap_or_default();
        return Err(format!("LLM API returned status {}: {}", resp.status(), err_text));
    }

    let stdout_text = resp.text().await.map_err(|e| format!("Failed to read response: {}", e))?;
    let stdout_text = stdout_text.trim();
    if stdout_text.is_empty() {
        return Err("LLM server returned empty response".to_string());
    }

    let json_val: serde_json::Value = serde_json::from_str(stdout_text)
        .map_err(|e| format!("Failed to parse JSON response: {}. Raw response: {}", e, stdout_text))?;

    if let Some(err_val) = json_val.get("error") {
        let err_msg = err_val.get("message")
            .and_then(|m| m.as_str())
            .unwrap_or_else(|| err_val.as_str().unwrap_or("Unknown error"));
        return Err(format!("LLM API returned error: {}", err_msg));
    }

    let content = if is_native_lm {
        json_val["output"][0]["content"]
            .as_str()
            .ok_or_else(|| format!("No output content found in native response: {}", json_val))?
    } else {
        json_val["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| format!("No message content found in OpenAI response: {}", json_val))?
    };

    Ok(content.to_string())
}
