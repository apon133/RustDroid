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

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(start_idx) = content.find("<read_file") {
        let sub = &content[start_idx..];
        if let Some(end_idx) = sub.find('>') {
            let tag_content = &sub[..end_idx];
            let path = extract_attribute(tag_content, "path");
            let start_line = extract_attribute(tag_content, "start_line").and_then(|s| s.parse::<u32>().ok());
            let end_line = extract_attribute(tag_content, "end_line").and_then(|s| s.parse::<u32>().ok());
            if let Some(p) = path {
                return Some(ToolCall::ReadFile { path: p, start_line, end_line });
            }
        }
        
        let path = extract_tag_value(sub, "path").or_else(|| extract_tag_value(content, "read_file"));
        let start_line = extract_tag_value(sub, "start_line").and_then(|s| s.parse::<u32>().ok());
        let end_line = extract_tag_value(sub, "end_line").and_then(|s| s.parse::<u32>().ok());
        if let Some(p) = path {
            return Some(ToolCall::ReadFile { path: p, start_line, end_line });
        }
    }
    None
}

// ponytail: whole-file reads > 24 KB are truncated; agent is told to use line ranges.
const MAX_FILE_BYTES: usize = 24 * 1024;

pub async fn execute(resolved_path: &str, path: &str, start_line: Option<u32>, end_line: Option<u32>) -> String {
    let full_path = format!("{}/{}", resolved_path, path);
    match api::read_file_api(&full_path).await {
        Ok(resp) => {
            if !resp.error.is_empty() {
                return format!("Error reading {}: {}", path, resp.error);
            }

            if let (Some(start), Some(end)) = (start_line, end_line) {
                if start == 0 || end < start {
                    return format!("Invalid line range specified: {}-{}", start, end);
                }
                let lines: Vec<&str> = resp.content.lines().collect();
                let total_lines = lines.len();

                let start_idx = (start - 1) as usize;
                let end_idx = std::cmp::min(end as usize, total_lines);

                if start_idx >= total_lines {
                    return format!("Line range {}-{} out of bounds (file has {} lines)", start, end, total_lines);
                }

                let sliced = lines[start_idx..end_idx].join("\n");
                format!(
                    "File content for {} (lines {} to {} of {}):\n```\n{}\n```",
                    path, start, end_idx, total_lines, sliced
                )
            } else {
                let content = &resp.content;
                let total_lines = content.lines().count();
                if content.len() > MAX_FILE_BYTES {
                    // Deliver the first MAX_FILE_BYTES worth of chars
                    let cutoff = content
                        .char_indices()
                        .map(|(i, _)| i)
                        .take_while(|&i| i < MAX_FILE_BYTES)
                        .last()
                        .unwrap_or(MAX_FILE_BYTES);
                    let shown_lines = content[..cutoff].lines().count();
                    format!(
                        "File content for {} (lines 1-{} of {} shown, file truncated — use start_line/end_line to read more):\n```\n{}\n```",
                        path, shown_lines, total_lines, &content[..cutoff]
                    )
                } else {
                    format!("File content for {}:\n```\n{}\n```", path, content)
                }
            }
        }
        Err(e) => format!("Failed to read file {}: {}", path, e),
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_read_file_tag() {
        let call = parse("<read_file>src/main.rs</read_file>").unwrap();
        assert_eq!(call, ToolCall::ReadFile {
            path: "src/main.rs".to_string(),
            start_line: None,
            end_line: None,
        });

        let call = parse("<read_file><path>src/main.rs</path><start_line>10</start_line><end_line>50</end_line></read_file>").unwrap();
        assert_eq!(call, ToolCall::ReadFile {
            path: "src/main.rs".to_string(),
            start_line: Some(10),
            end_line: Some(50),
        });

        let call = parse("<read_file path=\"src/main.rs\" start_line=\"10\" end_line=\"50\" />").unwrap();
        assert_eq!(call, ToolCall::ReadFile {
            path: "src/main.rs".to_string(),
            start_line: Some(10),
            end_line: Some(50),
        });
    }
}
