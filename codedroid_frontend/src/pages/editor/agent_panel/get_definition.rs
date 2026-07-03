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

fn detect_language(path: &str) -> &'static str {
    let lower_path = path.to_lowercase();
    if lower_path.ends_with(".rs") {
        "rust"
    } else if lower_path.ends_with(".js") || lower_path.ends_with(".jsx") {
        "javascript"
    } else if lower_path.ends_with(".ts") || lower_path.ends_with(".tsx") {
        "typescript"
    } else if lower_path.ends_with(".py") {
        "python"
    } else if lower_path.ends_with(".html") {
        "html"
    } else if lower_path.ends_with(".css") {
        "css"
    } else if lower_path.ends_with(".json") {
        "json"
    } else if lower_path.ends_with(".go") {
        "go"
    } else if lower_path.ends_with(".c") {
        "c"
    } else if lower_path.ends_with(".cpp") || lower_path.ends_with(".cc") || lower_path.ends_with(".cxx") || lower_path.ends_with(".h") || lower_path.ends_with(".hpp") {
        "cpp"
    } else if lower_path.ends_with(".java") {
        "java"
    } else if lower_path.ends_with(".dart") {
        "dart"
    } else if lower_path.ends_with(".rb") {
        "ruby"
    } else if lower_path.ends_with(".kt") || lower_path.ends_with(".kts") {
        "kotlin"
    } else if lower_path.ends_with(".swift") {
        "swift"
    } else if lower_path.ends_with(".vue") {
        "vue"
    } else if lower_path.ends_with(".svelte") {
        "svelte"
    } else if lower_path.ends_with(".php") {
        "php"
    } else if lower_path.ends_with(".cs") {
        "csharp"
    } else if lower_path.ends_with(".sh") || lower_path.ends_with(".bash") || lower_path.ends_with(".zsh") {
        "shell"
    } else if lower_path.ends_with(".sql") {
        "sql"
    } else if lower_path.ends_with(".yaml") || lower_path.ends_with(".yml") {
        "yaml"
    } else if lower_path.ends_with(".md") || lower_path.ends_with(".markdown") {
        "markdown"
    } else if lower_path.ends_with(".xml") {
        "xml"
    } else if lower_path.ends_with(".tf") {
        "terraform"
    } else if lower_path.ends_with(".sol") {
        "solidity"
    } else if lower_path.ends_with(".lua") {
        "lua"
    } else if lower_path.ends_with(".ex") || lower_path.ends_with(".exs") {
        "elixir"
    } else if lower_path.ends_with(".erl") {
        "erlang"
    } else if lower_path.ends_with(".clj") || lower_path.ends_with(".cljs") {
        "clojure"
    } else if lower_path.ends_with(".lisp") || lower_path.ends_with(".lsp") {
        "lisp"
    } else if lower_path.ends_with(".hs") {
        "haskell"
    } else if lower_path.ends_with(".scala") {
        "scala"
    } else if lower_path.ends_with(".pl") || lower_path.ends_with(".pm") {
        "perl"
    } else if lower_path.ends_with(".r") {
        "r"
    } else if lower_path.ends_with(".groovy") {
        "groovy"
    } else if lower_path.ends_with(".jl") {
        "julia"
    } else if lower_path.ends_with(".ps1") {
        "powershell"
    } else if lower_path.ends_with(".tex") {
        "latex"
    } else if lower_path.ends_with(".toml") {
        "toml"
    } else if lower_path.ends_with(".ini") {
        "ini"
    } else if lower_path.ends_with(".zig") {
        "zig"
    } else if lower_path.ends_with(".nim") {
        "nim"
    } else if lower_path.ends_with(".fs") || lower_path.ends_with(".fsi") {
        "fsharp"
    } else if lower_path.ends_with(".ml") || lower_path.ends_with(".mli") {
        "ocaml"
    } else if lower_path.ends_with("dockerfile") {
        "dockerfile"
    } else if lower_path.ends_with("makefile") {
        "makefile"
    } else {
        "text"
    }
}

pub fn parse(content: &str) -> Option<ToolCall> {
    if let Some(start_idx) = content.find("<get_definition") {
        let sub = &content[start_idx..];
        if let Some(end_idx) = sub.find('>') {
            let tag_content = &sub[..end_idx];
            let path = extract_attribute(tag_content, "path");
            let line = extract_attribute(tag_content, "line").and_then(|s| s.parse::<u32>().ok());
            let character = extract_attribute(tag_content, "character").and_then(|s| s.parse::<u32>().ok());
            if let (Some(p), Some(l), Some(c)) = (path, line, character) {
                return Some(ToolCall::GetDefinition { path: p, line: l, character: c });
            }
        }
        let path = extract_tag_value(sub, "path");
        let line = extract_tag_value(sub, "line").and_then(|s| s.parse::<u32>().ok());
        let character = extract_tag_value(sub, "character").and_then(|s| s.parse::<u32>().ok());
        if let (Some(p), Some(l), Some(c)) = (path, line, character) {
            return Some(ToolCall::GetDefinition { path: p, line: l, character: c });
        }
    }
    None
}

pub async fn execute(resolved_path: &str, path: &str, line: u32, character: u32) -> String {
    let full_path = format!("{}/{}", resolved_path, path);
    // 1. Read file content
    let content = match api::read_file_api(&full_path).await {
        Ok(resp) => {
            if resp.error.is_empty() {
                resp.content
            } else {
                return format!("Error reading file {} for definition lookup: {}", path, resp.error);
            }
        }
        Err(e) => return format!("Failed to read file {} for definition lookup: {}", path, e),
    };

    // 2. Call definition API
    let language = detect_language(path);
    match api::get_definition_api(&content, language, resolved_path, &full_path, line, character).await {
        Ok(resp) => {
            if resp.locations.is_empty() {
                format!("No definition locations found at {}:{}:{}", path, line, character)
            } else {
                let mut out = format!("Definitions found for symbol at {}:{}:{}:\n", path, line, character);
                for loc in resp.locations {
                    out.push_str(&format!(
                        "- File: {}\n  Range: Line {} (col {}) to Line {} (col {})\n",
                        loc.uri,
                        loc.range.start.line, loc.range.start.character,
                        loc.range.end.line, loc.range.end.character
                    ));
                }
                out
            }
        }
        Err(e) => format!("Failed to look up definition: {}", e),
    }
}
