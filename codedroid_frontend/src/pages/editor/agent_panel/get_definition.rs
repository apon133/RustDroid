use crate::api;
use super::tool_call::{extract_tag_value, ToolCall};

fn extract_attribute(tag_content: &str, attr_name: &str) -> Option<String> {
    let search = format!("{}=\"", attr_name);
    if let Some(idx) = tag_content.find(&search) {
        let after = &tag_content[idx + search.len()..];
        if let Some(end_idx) = after.find('"') {
            return Some(after[..end_idx].to_string());
        }
    }
    let search_single = format!("{}='", attr_name);
    if let Some(idx) = tag_content.find(&search_single) {
        let after = &tag_content[idx + search_single.len()..];
        if let Some(end_idx) = after.find('\'') {
            return Some(after[..end_idx].to_string());
        }
    }
    None
}

fn detect_language(path: &str) -> &'static str {
    if path.ends_with(".rs") {
        "rust"
    } else if path.ends_with(".js") || path.ends_with(".jsx") {
        "javascript"
    } else if path.ends_with(".ts") || path.ends_with(".tsx") {
        "typescript"
    } else if path.ends_with(".py") {
        "python"
    } else if path.ends_with(".html") {
        "html"
    } else if path.ends_with(".css") {
        "css"
    } else if path.ends_with(".json") {
        "json"
    } else {
        "text"
    }
}

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(start_idx) = content.find("<get_definition") {
        let sub = &content[start_idx..];
        if let Some(end_idx) = sub.find('>') {
            let tag_content = &sub[..end_idx];
            let path = extract_attribute(tag_content, "path");
            let line = extract_attribute(tag_content, "line").and_then(|s| s.parse::<u32>().ok());
            let character = extract_attribute(tag_content, "character").and_then(|s| s.parse::<u32>().ok());
            if let (Some(p), Some(l), Some(c)) = (path, line, character) {
                return Some(ToolCall::GetDefinition { path: p, line: l, character: c });
            }
        }
        let path = extract_tag_value(sub, "path");
        let line = extract_tag_value(sub, "line").and_then(|s| s.parse::<u32>().ok());
        let character = extract_tag_value(sub, "character").and_then(|s| s.parse::<u32>().ok());
        if let (Some(p), Some(l), Some(c)) = (path, line, character) {
            return Some(ToolCall::GetDefinition { path: p, line: l, character: c });
        }
    }
    None
}

pub async fn execute(resolved_path: &str, path: &str, line: u32, character: u32) -> String {
    let full_path = format!("{}/{}", resolved_path, path);
    // 1. Read file content
    let content = match api::read_file_api(&full_path).await {
        Ok(resp) => {
            if resp.error.is_empty() {
                resp.content
            } else {
                return format!("Error reading file {} for definition lookup: {}", path, resp.error);
            }
        }
        Err(e) => return format!("Failed to read file {} for definition lookup: {}", path, e),
    };

    // 2. Call definition API
    let language = detect_language(path);
    match api::get_definition_api(&content, language, resolved_path, &full_path, line, character).await {
        Ok(resp) => {
            if resp.locations.is_empty() {
                format!("No definition locations found at {}:{}:{}", path, line, character)
            } else {
                let mut out = format!("Definitions found for symbol at {}:{}:{}:\n", path, line, character);
                for loc in resp.locations {
                    out.push_str(&format!(
                        "- File: {}\n  Range: Line {} (col {}) to Line {} (col {})\n",
                        loc.uri,
                        loc.range.start.line, loc.range.start.character,
                        loc.range.end.line, loc.range.end.character
                    ));
                }
                out
            }
        }
        Err(e) => format!("Failed to look up definition: {}", e),
    }
}
