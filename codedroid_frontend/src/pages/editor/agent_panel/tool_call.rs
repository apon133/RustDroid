#[derive(Clone, PartialEq, Debug)]
pub enum ToolCall {
    ReadFile { path: String },
    ProposeDiff { path: String, new_content: String },
    WriteFile { path: String, content: String },
    ScanProject,
    RunCommand { command: String },
    DeleteFile { path: String },
}

pub fn sanitize_path(path: &str) -> String {
    path.chars()
        .filter(|&c| c != '"' && c != '\'' && c != '>' && c != '<')
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn extract_tag_value(content: &str, tag_name: &str) -> Option<String> {
    let open_tag = format!("<{}", tag_name);
    
    if let Some(start_idx) = content.find(&open_tag) {
        let sub = &content[start_idx..];
        
        // Case 1: Self-closing tag like <read_file path="src/main.rs" />
        if let Some(slash_idx) = sub.find("/>") {
            let tag_content = &sub[open_tag.len()..slash_idx];
            for attr in &["path=\"", "cmd=\"", "command=\""] {
                if let Some(attr_idx) = tag_content.find(attr) {
                    let after_attr = &tag_content[attr_idx + attr.len()..];
                    if let Some(quote_end) = after_attr.find('"') {
                        return Some(sanitize_path(&after_attr[..quote_end]));
                    }
                }
            }
        }
        
        // Case 2: Matching close tag or generic close tags
        let close_tag = format!("</{}>", tag_name);
        let mut end_idx_in_sub = None;
        for potential_end in &[&close_tag, "</arg_value>", "</tool_call>"] {
            if let Some(idx) = sub.find(potential_end) {
                if end_idx_in_sub.is_none() || idx < end_idx_in_sub.unwrap() {
                    end_idx_in_sub = Some(idx);
                }
            }
        }
        
        if let Some(end_idx) = end_idx_in_sub {
            let tag_and_body = &sub[..end_idx];
            if let Some(open_tag_end) = tag_and_body.find('>') {
                let tag_header = &tag_and_body[..open_tag_end];
                let body = &tag_and_body[open_tag_end + 1..];
                
                for attr_prefix in &["path=", "cmd=", "command="] {
                    if let Some(attr_idx) = tag_header.find(attr_prefix) {
                        let after_attr = &tag_header[attr_idx + attr_prefix.len()..];
                        let first_char = after_attr.chars().next();
                        let (start_offset, end_char) = match first_char {
                            Some('"') => (1, '"'),
                            Some('\'') => (1, '\''),
                            _ => (0, ' '),
                        };
                        let val_part = &after_attr[start_offset..];
                        let val_len = if end_char == ' ' {
                            val_part.find(|c| c == ' ' || c == '>').unwrap_or(val_part.len())
                        } else {
                            val_part.find(end_char).unwrap_or_else(|| {
                                val_part.find(|c| c == ' ' || c == '>').unwrap_or(val_part.len())
                            })
                        };
                        return Some(sanitize_path(&val_part[..val_len]));
                    }
                }
                
                let mut body_str = body;
                let trimmed = body_str.trim_start();
                if trimmed.starts_with("path=") || trimmed.starts_with("cmd=") || trimmed.starts_with("command=") {
                    if let Some(next_gt) = body_str.find('>') {
                        body_str = &body_str[next_gt + 1..];
                    }
                }
                
                return Some(body_str.trim().to_string());
            } else {
                // Malformed opening tag like <read_file src/main.rs
                let body = tag_and_body[open_tag.len()..].trim();
                return Some(body.trim().to_string());
            }
        }
    }
    None
}

pub fn strip_markdown_code_block(content: &str) -> String {
    let mut content = content.trim().to_string();

    // Strip leaked closing think tags at the end
    if content.ends_with("</think>") {
        content = content[..content.len() - "</think>".len()].trim().to_string();
    }

    // Strip leaked opening and closing think tags at the start/middle
    if content.starts_with("<think>") {
        if let Some(think_end) = content.find("</think>") {
            content = content[think_end + "</think>".len()..].trim().to_string();
        }
    }

    // Strip markdown code block wrappers
    if content.starts_with("```") {
        if let Some(first_newline) = content.find('\n') {
            let after_first_line = &content[first_newline + 1..];
            if after_first_line.ends_with("```") {
                content = after_first_line[..after_first_line.len() - 3].trim().to_string();
            } else {
                content = after_first_line.trim().to_string();
            }
        }
    } else if content.ends_with("```") {
        content = content[..content.len() - 3].trim().to_string();
    }

    // Check again just in case thinking tag was inside the markdown block
    if content.ends_with("</think>") {
        content = content[..content.len() - "</think>".len()].trim().to_string();
    }

    content
}

pub fn parse_tool_call(content: &str) -> Option<ToolCall> {
    // 1. Propose Diff (highest priority as it contains multiline file contents)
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

    // 2. Write File
    if let Some(start_idx) = content.find("<write_file") {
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
                for potential_end in &["</write_file>", "</arg_value>", "</tool_call>"] {
                    if let Some(idx) = body.find(potential_end) {
                        end_idx = end_idx.min(idx);
                    }
                }
                let content = strip_markdown_code_block(&body[..end_idx]);
                return Some(ToolCall::WriteFile { path, content });
            }
        }
    }

    // 3. Read File
    if let Some(path) = extract_tag_value(content, "read_file") {
        return Some(ToolCall::ReadFile { path });
    }

    // 4. Scan Project
    if content.contains("scan_project") {
        return Some(ToolCall::ScanProject);
    }

    // 5. Run Command
    if let Some(command) = extract_tag_value(content, "run_command") {
        return Some(ToolCall::RunCommand { command });
    }

    // 6. Delete File
    if let Some(path) = extract_tag_value(content, "delete_file") {
        return Some(ToolCall::DeleteFile { path });
    }

    None
}
