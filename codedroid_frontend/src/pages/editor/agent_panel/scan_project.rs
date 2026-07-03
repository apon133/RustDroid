use crate::api;
use super::tool_call::ToolCall;

pub fn parse(content: &str) -> Option<ToolCall> {
    if content.contains("scan_project") {
        return Some(ToolCall::ScanProject);
    }
    None
}

pub async fn execute(resolved_path: &str) -> String {
    match api::scan_project_api(resolved_path).await {
        Ok(resp) => {
            if !resp.error.is_empty() {
                format!("Error scanning project: {}", resp.error)
            } else {
                let mut out = String::from("Project files:\n");
                for f in resp.files {
                    let suffix = if f.is_dir { "/" } else { "" };
                    out.push_str(&format!("- {}{}\n", f.rel_path, suffix));
                }
                out
            }
        }
        Err(e) => format!("Failed to scan project: {}", e),
    }
}
