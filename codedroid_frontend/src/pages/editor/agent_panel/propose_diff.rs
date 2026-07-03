use super::tool_call::{sanitize_path, strip_markdown_code_block, ToolCall};

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(start_idx) = content.find("<propose_diff") {
        let sub = &content[start_idx..];
        let mut path = None;
        for quote_style in &["path=\"", "path='", "path="] {
            if let Some(p_idx) = sub.find(quote_style) {
                let after_path = &sub[p_idx + quote_style.len()..];
                let end_char = if quote_style.ends_with('"') {
                    '"'
                } else if quote_style.ends_with('\'') {
                    '\''
                } else {
                    ' '
                };
                
                let path_len = if end_char == ' ' {
                    after_path.find(|c| c == ' ' || c == '>').unwrap_or(after_path.len())
                } else {
                    after_path.find(end_char).unwrap_or_else(|| {
                        after_path.find(|c| c == ' ' || c == '>').unwrap_or(after_path.len())
                    })
                };
                let raw_path = after_path[..path_len].to_string();
                path = Some(sanitize_path(&raw_path));
                break;
            }
        }
        
        if let Some(path) = path {
            if let Some(open_tag_end) = sub.find('>') {
                let mut body = &sub[open_tag_end + 1..];
                let trimmed = body.trim_start();
                if trimmed.starts_with("path=") {
                    if let Some(next_gt) = body.find('>') {
                        body = &body[next_gt + 1..];
                    }
                }
                
                let mut end_idx = body.len();
                for potential_end in &["</propose_diff>", "</arg_value>", "</tool_call>"] {
                    if let Some(idx) = body.find(potential_end) {
                        end_idx = end_idx.min(idx);
                    }
                }
                let new_content = strip_markdown_code_block(&body[..end_idx]);
                return Some(ToolCall::ProposeDiff { path, new_content });
            }
        }
    }
    None
}
