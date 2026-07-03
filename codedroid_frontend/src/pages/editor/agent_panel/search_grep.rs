use crate::api;
use super::tool_call::{extract_tag_value, ToolCall};

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(query) = extract_tag_value(content, "search_grep") {
        return Some(ToolCall::SearchGrep { query });
    }
    None
}

// ponytail: 8 KB cap — grep on big repos returns thousands of lines, most useless.
const MAX_GREP_BYTES: usize = 8 * 1024;

fn truncate_head(s: &str, limit: usize) -> String {
    if s.len() <= limit {
        return s.to_string();
    }
    let cutoff = s
        .char_indices()
        .map(|(i, _)| i)
        .take_while(|&i| i < limit)
        .last()
        .unwrap_or(limit);
    let shown = s[..cutoff].lines().count();
    format!(
        "{}\n[...truncated — {} lines shown, refine query to narrow results...]",
        &s[..cutoff],
        shown
    )
}

pub async fn execute(resolved_path: &str, query: &str) -> String {
    let escaped_query = query.replace('"', "\\\"");
    let cmd = format!(
        "grep -rnI --exclude-dir=.git --exclude-dir=target --exclude-dir=node_modules --exclude-dir=dist -e \"{}\" .",
        escaped_query
    );
    match api::run_command_api(resolved_path, &cmd).await {
        Ok(resp) => {
            if resp.output.trim().is_empty() && resp.error.trim().is_empty() {
                format!("No matches found for query: '{}'", query)
            } else {
                format!(
                    "Grep matches for query '{}':\nStdout:\n{}\nStderr:\n{}",
                    query,
                    truncate_head(&resp.output, MAX_GREP_BYTES),
                    resp.error.trim()
                )
            }
        }
        Err(e) => format!("Failed to run grep search: {}", e),
    }
}
