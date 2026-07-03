use serde::{Deserialize, Serialize};
use crate::api;
use crate::models::Settings;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ChatMessage {
    pub role: String, // "user", "assistant", "system"
    pub content: String,
}

pub async fn call_llm(
    project_path: &str,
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

    let json_str = serde_json::to_string(&body).map_err(|e| format!("Failed to serialize request body: {}", e))?;
    
    let temp_filename = ".codedroid_temp_llm.json";
    let temp_out_filename = ".codedroid_temp_llm_out.json";
    let temp_status_filename = ".codedroid_temp_llm_status.txt";
    let temp_err_filename = ".codedroid_temp_llm_err.txt";

    let auth_header = if !settings.ai_api_key.is_empty() {
        format!("-H \"Authorization: Bearer {}\" ", settings.ai_api_key)
    } else {
        "".to_string()
    };

    // Use heredoc to write the JSON content directly inside the shell,
    // avoiding the backend sync_file API which has directory creation quirks.
    let combined_cmd = format!(
        "cat << 'EOF' > {}\n{}\nEOF\ncurl -s -X POST {} -H \"Content-Type: application/json\" -d @{} \"{}\" > {} 2> {} && echo done > {}",
        temp_filename,
        json_str,
        auth_header,
        temp_filename,
        url,
        temp_out_filename,
        temp_err_filename,
        temp_status_filename
    );

    // Spawn the shell command
    let cmd_res = api::run_command_api(project_path, &combined_cmd).await;

    let spawn_success = match &cmd_res {
        Ok(resp) => resp.success,
        Err(_) => false,
    };

    let mut response_content = None;
    let mut poll_error = None;

    if spawn_success {
        let mut attempts = 0;
        let max_attempts = 100; // 100 * 500ms = 50 seconds max wait
        let mut completed = false;

        let check_cmd = format!("cat {} 2>/dev/null || type {} 2>nul", temp_status_filename, temp_status_filename);

        while attempts < max_attempts {
            gloo_timers::future::TimeoutFuture::new(500).await;
            attempts += 1;

            if let Ok(resp) = api::run_command_api(project_path, &check_cmd).await {
                if resp.success && resp.output.trim() == "done" {
                    completed = true;
                    break;
                }
            }
        }

        if completed {
            let read_out_cmd = format!("cat {} 2>/dev/null || type {} 2>nul", temp_out_filename, temp_out_filename);
            match api::run_command_api(project_path, &read_out_cmd).await {
                Ok(resp) => {
                    if resp.success {
                        response_content = Some(resp.output);
                    } else {
                        poll_error = Some(format!("Failed to read LLM response: {}", resp.error));
                    }
                }
                Err(e) => {
                    poll_error = Some(format!("Failed to read LLM response: {}", e));
                }
            }
        } else {
            let read_err_cmd = format!("cat {} 2>/dev/null || type {} 2>nul", temp_err_filename, temp_err_filename);
            let mut err_msg = "LLM request timed out after 50 seconds.".to_string();
            if let Ok(resp) = api::run_command_api(project_path, &read_err_cmd).await {
                if resp.success && !resp.output.trim().is_empty() {
                    err_msg = format!("LLM request failed: {}", resp.output.trim());
                }
            }
            poll_error = Some(err_msg);
        }
    } else {
        poll_error = Some(match cmd_res {
            Ok(resp) => format!("Failed to spawn curl: {}. Stderr: {}", resp.output, resp.error),
            Err(e) => format!("Failed to spawn curl: {}", e),
        });
    }

    // Clean up temporary files using shell commands
    let cleanup_cmd = format!(
        "rm -f {} {} {} {} 2>/dev/null || del /f /q {} {} {} {} 2>nul",
        temp_filename, temp_out_filename, temp_err_filename, temp_status_filename,
        temp_filename, temp_out_filename, temp_err_filename, temp_status_filename
    );
    let _ = api::run_command_api(project_path, &cleanup_cmd).await;

    if let Some(err) = poll_error {
        return Err(err);
    }

    let stdout_text = response_content.unwrap_or_default();
    let stdout_text = stdout_text.trim();
    if stdout_text.is_empty() {
        return Err("Local LLM server returned empty response".to_string());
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
