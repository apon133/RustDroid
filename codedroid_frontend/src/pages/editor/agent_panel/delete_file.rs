use crate::api;
use super::tool_call::{extract_tag_value, ToolCall};

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(path) = extract_tag_value(content, "delete_file") {
        return Some(ToolCall::DeleteFile { path });
    }
    None
}

pub async fn execute(resolved_path: &str, path: &str) -> String {
    let full_path = format!("{}/{}", resolved_path, path);
    match api::delete_file_api(&full_path, false).await {
        Ok(_) => format!("File {} deleted successfully", path),
        Err(e) => format!("Failed to delete file {}: {}", path, e),
    }
}
