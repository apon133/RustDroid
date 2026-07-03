use crate::api;
use super::tool_call::{extract_tag_value, ToolCall};

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(path) = extract_tag_value(content, "list_dir") {
        return Some(ToolCall::ListDir { path });
    }
    if content.contains("<list_dir") {
        return Some(ToolCall::ListDir { path: String::new() });
    }
    None
}

pub async fn execute(resolved_path: &str, path: &str) -> String {
    let target_dir = if path.trim().is_empty() {
        String::from(".")
    } else {
        path.trim().to_string()
    };
    // List directory content using find to get a clean tree-like output up to 2 levels deep
    let cmd = format!("find \"{}\" -maxdepth 2 -not -path '*/.*' | sort", target_dir.replace('"', "\\\""));
    match api::run_command_api(resolved_path, &cmd).await {
        Ok(resp) => {
            if resp.output.trim().is_empty() && resp.error.trim().is_empty() {
                format!("Directory '{}' is empty or does not exist.", target_dir)
            } else {
                format!(
                    "Directory structure for '{}':\nStdout:\n{}\nStderr:\n{}",
                    target_dir, resp.output, resp.error
                )
            }
        }
        Err(e) => format!("Failed to list directory: {}", e),
    }
}
