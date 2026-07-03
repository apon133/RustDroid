use crate::api;
use super::tool_call::{extract_tag_value, ToolCall};

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(query) = extract_tag_value(content, "search_grep") {
        return Some(ToolCall::SearchGrep { query });
    }
    None
}

pub async fn execute(resolved_path: &str, query: &str) -> String {
    let escaped_query = query.replace('"', "\\\"");
    // Run grep command inside the project directory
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
                    query, resp.output, resp.error
                )
            }
        }
        Err(e) => format!("Failed to run grep search: {}", e),
    }
}
