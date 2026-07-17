#[derive(Clone, PartialEq, Debug)]
pub enum ToolCall {
    ReadFile {
        path: String,
        start_line: Option<u32>,
        end_line: Option<u32>,
    },
    ProposeDiff {
        path: String,
        new_content: String,
    },
    WriteFile {
        path: String,
        content: String,
    },
    ScanProject,
    RunCommand {
        command: String,
    },
    DeleteFile {
        path: String,
    },
    SearchGrep {
        query: String,
    },
    ListDir {
        path: String,
    },
    GetDefinition {
        path: String,
        line: u32,
        character: u32,
    },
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
                            val_part
                                .find(|c| c == ' ' || c == '>')
                                .unwrap_or(val_part.len())
                        } else {
                            val_part.find(end_char).unwrap_or_else(|| {
                                val_part
                                    .find(|c| c == ' ' || c == '>')
                                    .unwrap_or(val_part.len())
                            })
                        };
                        return Some(sanitize_path(&val_part[..val_len]));
                    }
                }

                let mut body_str = body;
                let trimmed = body_str.trim_start();
                if trimmed.starts_with("path=")
                    || trimmed.starts_with("cmd=")
                    || trimmed.starts_with("command=")
                {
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
        content = content[..content.len() - "</think>".len()]
            .trim()
            .to_string();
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
                content = after_first_line[..after_first_line.len() - 3]
                    .trim()
                    .to_string();
            } else {
                content = after_first_line.trim().to_string();
            }
        }
    } else if content.ends_with("```") {
        content = content[..content.len() - 3].trim().to_string();
    }

    // Check again just in case thinking tag was inside the markdown block
    if content.ends_with("</think>") {
        content = content[..content.len() - "</think>".len()]
            .trim()
            .to_string();
    }

    content
}

pub fn parse_all_tool_calls(mut content: &str) -> Vec<ToolCall> {
    let mut tools = Vec::new();
    while !content.is_empty() {
        let mut earliest_tag = None;
        let mut earliest_pos = None;

        let tags = [
            "<propose_diff",
            "<write_file",
            "<read_file",
            "<scan_project",
            "<run_command",
            "<delete_file",
            "<search_grep",
            "<list_dir",
            "<get_definition",
        ];

        for tag in &tags {
            if let Some(pos) = content.find(tag) {
                if earliest_pos.is_none() || pos < earliest_pos.unwrap() {
                    earliest_pos = Some(pos);
                    earliest_tag = Some(*tag);
                }
            }
        }

        if let (Some(pos), Some(tag)) = (earliest_pos, earliest_tag) {
            let sub = &content[pos..];
            let parsed_tool = match tag {
                "<propose_diff" => super::propose_diff::parse(sub),
                "<write_file" => super::write_file::parse(sub),
                "<read_file" => super::read_file::parse(sub),
                "<scan_project" => super::scan_project::parse(sub),
                "<run_command" => super::run_command::parse(sub),
                "<delete_file" => super::delete_file::parse(sub),
                "<search_grep" => super::search_grep::parse(sub),
                "<list_dir" => super::list_dir::parse(sub),
                "<get_definition" => super::get_definition::parse(sub),
                _ => None,
            };

            if let Some(tool) = parsed_tool {
                tools.push(tool);

                let closing_tag = match tag {
                    "<propose_diff" => "</propose_diff>",
                    "<write_file" => "</write_file>",
                    "<read_file" => "</read_file>",
                    "<scan_project" => "</scan_project>",
                    "<run_command" => "</run_command>",
                    "<delete_file" => "</delete_file>",
                    "<search_grep" => "</search_grep>",
                    "<list_dir" => "</list_dir>",
                    "<get_definition" => "</get_definition>",
                    _ => "",
                };

                let mut advance_by = 1;
                if let Some(gt_idx) = sub.find('>') {
                    let header = &sub[..gt_idx];
                    if header.ends_with('/') {
                        advance_by = pos + gt_idx + 1;
                    } else if let Some(close_idx) = sub.find(closing_tag) {
                        advance_by = pos + close_idx + closing_tag.len();
                    } else {
                        advance_by = pos + gt_idx + 1;
                    }
                }

                if advance_by <= pos {
                    advance_by = pos + 1;
                }
                content = &content[advance_by..];
            } else {
                content = &content[pos + 1..];
            }
        } else {
            break;
        }
    }
    tools
}
