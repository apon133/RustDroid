use crate::api;
use super::tool_call::{extract_tag_value, ToolCall};

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(command) = extract_tag_value(content, "run_command") {
        return Some(ToolCall::RunCommand { command });
    }
    None
}

pub async fn execute(resolved_path: &str, command: &str) -> (String, Option<u32>) {
    match api::run_command_api(resolved_path, command).await {
        Ok(resp) => {
            let status = if resp.success { "Success" } else { "Failed" };
            let msg = format!(
                "Command executed with status: {}\nStdout:\n{}\nStderr:\n{}",
                status, resp.output, resp.error
            );
            (msg, resp.pid)
        }
        Err(e) => (format!("Failed to execute command: {}", e), None),
    }
}
