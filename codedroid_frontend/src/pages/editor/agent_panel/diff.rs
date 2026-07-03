pub fn generate_line_diff(original: &str, new_text: &str) -> String {
    let orig_lines: Vec<&str> = original.lines().collect();
    let new_lines: Vec<&str> = new_text.lines().collect();
    let n = orig_lines.len();
    let m = new_lines.len();
    
    let mut dp = vec![vec![0; m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            if orig_lines[i-1] == new_lines[j-1] {
                dp[i][j] = dp[i-1][j-1] + 1;
            } else {
                dp[i][j] = dp[i-1][j].max(dp[i][j-1]);
            }
        }
    }
    
    let mut diff_lines = Vec::new();
    let mut i = n;
    let mut j = m;
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && orig_lines[i-1] == new_lines[j-1] {
            diff_lines.push(format!(" {}", orig_lines[i-1]));
            i -= 1;
            j -= 1;
        } else if j > 0 && (i == 0 || dp[i][j-1] >= dp[i-1][j]) {
            diff_lines.push(format!("+{}", new_lines[j-1]));
            j -= 1;
        } else if i > 0 && (j == 0 || dp[i-1][j] > dp[i][j-1]) {
            diff_lines.push(format!("-{}", orig_lines[i-1]));
            i -= 1;
        }
    }
    diff_lines.reverse();
    diff_lines.join("\n")
}

pub fn apply_search_replace(original: &str, edit_block: &str) -> Result<String, String> {
    let mut current_text = original.replace("\r\n", "\n");
    let normalized_edit = edit_block.replace("\r\n", "\n");

    let has_search_marker = normalized_edit.contains("<<<<<<< SEARCH") 
        || normalized_edit.contains("<search>") 
        || normalized_edit.contains("<SEARCH>");
        
    if !has_search_marker {
        // Fallback: it's the entire new content
        return Ok(edit_block.to_string());
    }

    let mut last_pos = 0;
    
    let find_first_of = |text: &str, patterns: &[&'static str], start: usize| -> Option<(usize, &'static str)> {
        let mut min_pos = None;
        let mut chosen_pattern = "";
        for &pattern in patterns {
            if let Some(pos) = text[start..].find(pattern) {
                let abs_pos = start + pos;
                if min_pos.is_none() || abs_pos < min_pos.unwrap() {
                    min_pos = Some(abs_pos);
                    chosen_pattern = pattern;
                }
            }
        }
        min_pos.map(move |pos| (pos, chosen_pattern))
    };

    let start_markers = &["<<<<<<< SEARCH", "<search>", "<SEARCH>"];
    let boundary_markers = &["=======", "<<<<<<< REPLACE", "<replace>", "<REPLACE>", "</search>", "</SEARCH>"];
    let end_markers = &[">>>>>>> REPLACE", "</replace>", "</REPLACE>"];

    while let Some((start_idx, start_marker)) = find_first_of(&normalized_edit, start_markers, last_pos) {
        let search_start_content = start_idx + start_marker.len();
        
        let Some((boundary_idx, boundary_marker)) = find_first_of(&normalized_edit, boundary_markers, search_start_content) else {
            return Err("Malformed edit block: could not find boundary (like ======= or <replace>) after search block start.".to_string());
        };
        
        let mut replace_start_content = boundary_idx + boundary_marker.len();
        
        // Skip optional intermediate markers
        let mut temp_pos = replace_start_content;
        while temp_pos < normalized_edit.len() {
            let next_char = normalized_edit[temp_pos..].chars().next().unwrap_or(' ');
            if next_char.is_whitespace() {
                temp_pos += next_char.len_utf8();
            } else if normalized_edit[temp_pos..].starts_with("<replace>") {
                temp_pos += "<replace>".len();
                replace_start_content = temp_pos;
            } else if normalized_edit[temp_pos..].starts_with("<REPLACE>") {
                temp_pos += "<REPLACE>".len();
                replace_start_content = temp_pos;
            } else if normalized_edit[temp_pos..].starts_with("<<<<<<< REPLACE") {
                temp_pos += "<<<<<<< REPLACE".len();
                replace_start_content = temp_pos;
            } else {
                break;
            }
        }

        let end_idx = match find_first_of(&normalized_edit, end_markers, replace_start_content) {
            Some((pos, _)) => pos,
            None => {
                match find_first_of(&normalized_edit, start_markers, replace_start_content) {
                    Some((pos, _)) => pos,
                    None => normalized_edit.len()
                }
            }
        };

        let mut search_content = &normalized_edit[search_start_content..boundary_idx];
        let mut replace_content = &normalized_edit[replace_start_content..end_idx];

        if search_content.starts_with('\n') {
            search_content = &search_content[1..];
        }
        if search_content.ends_with('\n') {
            search_content = &search_content[..search_content.len() - 1];
        }
        
        if replace_content.starts_with('\n') {
            replace_content = &replace_content[1..];
        }
        if replace_content.ends_with('\n') {
            replace_content = &replace_content[..replace_content.len() - 1];
        }

        if let Some(pos) = current_text.find(search_content) {
            current_text.replace_range(pos..pos + search_content.len(), replace_content);
        } else {
            let trimmed_search = search_content.trim();
            if !trimmed_search.is_empty() {
                if let Some(pos) = current_text.find(trimmed_search) {
                    current_text.replace_range(pos..pos + trimmed_search.len(), replace_content.trim());
                    last_pos = end_idx + 1;
                    continue;
                }
            }

            return Err(format!(
                "Could not find the SEARCH block in the file. Make sure the SEARCH block matches the file content EXACTLY (including whitespace and comments).\n\nSEARCH block:\n```\n{}\n```",
                search_content
            ));
        }

        last_pos = end_idx + 1;
    }

    Ok(current_text)
}
