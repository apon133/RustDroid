use crate::api;
use super::tool_call::{extract_tag_value, ToolCall};

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(command) = extract_tag_value(content, "run_command") {
        return Some(ToolCall::RunCommand { command });
    }
    None
}

// ponytail: 8 KB cap keeps token cost flat even for noisy build logs.
// Errors cluster at the tail, so we keep the end, not the start.
const MAX_OUTPUT_BYTES: usize = 8 * 1024;

fn truncate_tail(s: &str, limit: usize) -> String {
    if s.len() <= limit {
        return s.to_string();
    }
    let start = s.len() - limit;
    // align to char boundary
    let start = s
        .char_indices()
        .map(|(i, _)| i)
        .find(|&i| i >= start)
        .unwrap_or(start);
    format!("[...truncated {} bytes...]\n{}", s.len() - start, &s[start..])
}

pub async fn execute(resolved_path: &str, command: &str) -> (String, Option<u32>) {
    match api::run_command_api(resolved_path, command).await {
        Ok(resp) => {
            let status = if resp.success { "Success" } else { "Failed" };
            let stdout = truncate_tail(&resp.output, MAX_OUTPUT_BYTES);
            let stderr = truncate_tail(&resp.error, MAX_OUTPUT_BYTES);
            let msg = format!(
                "Command executed with status: {}\nStdout:\n{}\nStderr:\n{}",
                status, stdout, stderr
            );
            (msg, resp.pid)
        }
        Err(e) => (format!("Failed to execute command: {}", e), None),
    }
}
