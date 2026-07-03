use crate::api;
use super::tool_call::{extract_tag_value, ToolCall};

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(path) = extract_tag_value(content, "read_file") {
        return Some(ToolCall::ReadFile { path });
    }
    None
}

pub async fn execute(resolved_path: &str, path: &str) -> String {
    let full_path = format!("{}/{}", resolved_path, path);
    match api::read_file_api(&full_path).await {
        Ok(resp) => {
            if resp.error.is_empty() {
                format!("File content for {}:\n```\n{}\n```", path, resp.content)
            } else {
                format!("Error reading {}: {}", path, resp.error)
            }
        }
        Err(e) => format!("Failed to read file {}: {}", path, e),
    }
}
