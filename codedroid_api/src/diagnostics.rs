use crate::lsp::{self, Diagnostic, Position, Range};
use crate::utils::resolve_project_dir;
use axum::Json;
use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;

#[derive(Deserialize)]
pub struct DiagnosticsRequest {
    pub code: String,
    pub language: String,
    pub project_path: String,
    pub file_path: Option<String>,
}

#[derive(Serialize)]
pub struct DiagnosticsResponse {
    pub diagnostics: Vec<Diagnostic>,
}

// csharp-ls on Android spawns a Roslyn BuildHost subprocess that cannot
// establish IPC (AF_UNIX blocked between app processes), so it never loads
// the project and publishes no diagnostics. Fall back to `dotnet build` and
// parse MSBuild error/warning output, which is reliable in the sandbox.
// ponytail: minimal MSBuild line parser, covers `error CSxxxx`/`warning`.
fn csharp_build_diagnostics(project_dir: &str) -> Vec<Diagnostic> {
    let out = Command::new("dotnet")
        .args(["build", "--nologo", "/clp:NoSummary"])
        .current_dir(project_dir)
        .output();

    let output = match out {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            s.push_str(&String::from_utf8_lossy(&o.stderr));
            s
        }
        Err(e) => {
            crate::utils::log_message(&format!("❌ [csharp build] failed to spawn: {}", e));
            return vec![];
        }
    };

    // Match:  path/file.cs(line,col,endline,endcol): error|warning CSxxxx: message
    let re = regex::Regex::new(
        r"(?m)^.*?\.cs\((\d+),(\d+)(?:,(\d+),(\d+))?\):\s*(error|warning)\s+\w+:\s*(.*)$",
    )
    .unwrap();

    let mut diags = vec![];
    for cap in re.captures_iter(&output) {
        let line: u32 = cap[1].parse::<u32>().unwrap_or(1).saturating_sub(1);
        let col: u32 = cap[2].parse::<u32>().unwrap_or(1).saturating_sub(1);
        let end_line: u32 = cap
            .get(3)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(cap[1].parse::<u32>().unwrap_or(1))
            .saturating_sub(1);
        let end_col: u32 = cap
            .get(4)
            .and_then(|m| m.as_str().parse::<u32>().ok())
            .unwrap_or(cap[2].parse::<u32>().unwrap_or(1))
            .saturating_sub(1);
        let severity = if &cap[5] == "error" { 1 } else { 2 };
        let range = Range {
            start: Position {
                line,
                character: col,
            },
            end: Position {
                line: end_line,
                character: end_col,
            },
        };
        diags.push(Diagnostic {
            range,
            severity: Some(severity),
            code: None,
            source: Some("dotnet build".to_string()),
            message: cap[6].trim().to_string(),
            file: None,
        });
    }
    diags
}

pub async fn get_diagnostics_handler(
    Json(payload): Json<DiagnosticsRequest>,
) -> Json<DiagnosticsResponse> {
    let lang = payload.language.to_lowercase();
    let project_dir = resolve_project_dir(&payload.project_path);
    let file_uri = if let Some(ref rel_path) = payload.file_path {
        format!("file://{}/{}", project_dir, rel_path)
    } else {
        match lang.as_str() {
            "rust" => format!("file://{}/src/main.rs", project_dir),
            "python" => format!("file://{}/main.py", project_dir),
            "javascript" => format!("file://{}/main.js", project_dir),
            "typescript" => format!("file://{}/main.ts", project_dir),
            "jsx" => format!("file://{}/main.jsx", project_dir),
            "tsx" => format!("file://{}/main.tsx", project_dir),
            "go" => format!("file://{}/main.go", project_dir),
            "c" => format!("file://{}/main.c", project_dir),
            "cpp" => format!("file://{}/main.cpp", project_dir),
            "dart" => format!("file://{}/lib/main.dart", project_dir),
            "ruby" => format!("file://{}/main.rb", project_dir),
            "kotlin" => format!("file://{}/main.kt", project_dir),
            "swift" => format!("file://{}/main.swift", project_dir),
            "csharp" => format!("file://{}/Program.cs", project_dir),
            "html" => format!("file://{}/index.html", project_dir),
            "css" => format!("file://{}/style.css", project_dir),
            "vue" => format!("file://{}/Component.vue", project_dir),
            "svelte" => format!("file://{}/Component.svelte", project_dir),
            "angular" => format!("file://{}/src/app/app.component.html", project_dir),
            _ => format!("file://{}/main.txt", project_dir),
        }
    };

    let lsp_cmd = match lang.as_str() {
        "rust" => Some(("rust-analyzer", vec![])),
        "python" => Some(("pylsp", vec![])),
        "javascript" | "typescript" | "jsx" | "tsx" => {
            Some(("typescript-language-server", vec!["--stdio"]))
        }
        "go" => Some(("gopls", vec![])),
        "c" | "cpp" => Some(("clangd", vec![])),
        "dart" => Some(("dart", vec!["language-server"])),
        "ruby" => Some(("solargraph", vec!["stdio"])),
        "kotlin" => Some(("kotlin-language-server", vec![])),
        "swift" => Some(("sourcekit-lsp", vec![])),
        "csharp" => Some(("csharp-ls", vec![])),
        "html" => Some(("vscode-html-language-server", vec!["--stdio"])),
        "css" => Some(("vscode-css-language-server", vec!["--stdio"])),
        "vue" => Some(("vue-language-server", vec!["--stdio"])),
        "svelte" => Some(("svelteserver", vec!["--stdio"])),
        "angular" => Some(("ngserver", vec!["--stdio"])),
        _ => None,
    };
    let mut diagnostics = vec![];

    if let Some((cmd, args)) = lsp_cmd {
        let server_key = format!("{}:{}", lang, project_dir);
        let servers_arc = lsp::get_servers();

        // Scope 1: Initialize server and sync file
        let mut start_version = 0;
        let mut client_found = false;

        // Scope 1: Initialize server and sync file
        {
            let mut servers = servers_arc.lock().unwrap();
            if !servers.get(&server_key).map(|c| c.is_alive()).unwrap_or(false) {
                servers.remove(&server_key);
                let root_uri = format!("file://{}", project_dir);
                // Python LSP (`pylsp`) may not be on PATH as a script; fall back to
                // `python3 -m pylsp` so it resolves through the interpreter.
                let (final_cmd, final_args): (String, Vec<String>) = if cmd == "pylsp" {
                    let (c, a) = crate::utils::resolve_pylsp();
                    (c, a)
                } else {
                    (crate::utils::resolve_lsp_executable(&lang, cmd), args.iter().map(|s| s.to_string()).collect())
                };

                println!(
                    "🚀 Starting LSP server for {}: {} {:?} (root: {})",
                    lang, final_cmd, final_args, root_uri
                );
                match lsp::LspClient::new(&final_cmd, &final_args, Some(&root_uri)) {
                    Ok(client) => {
                        servers.insert(server_key.clone(), client);
                    }
                    Err(e) => {
                        println!("❌ Failed to start LSP server for {}: {}", lang, e);
                    }
                }
            }

            if let Some(client) = servers.get_mut(&server_key) {
                // Write the current code to disk
                if let Some(ref rel_path) = payload.file_path {
                    let dest_path = format!("{}/{}", project_dir, rel_path);
                    if let Some(parent) = std::path::Path::new(&dest_path).parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let should_write = match fs::read_to_string(&dest_path) {
                        Ok(existing) => existing != payload.code,
                        Err(_) => true,
                    };
                    if should_write {
                        let _ = fs::write(&dest_path, &payload.code);
                    }
                }

                // Get starting version
                start_version = client.get_diagnostics_version(&file_uri);
                client_found = true;

                // Trigger document synchronization/change notification in LSP so that it starts compiling and publishes diagnostics
                let _ = client.notify_file_changed(&file_uri, &payload.code, &lang);
                let _ = client.notify_file_saved(&file_uri);

                // For pull-diagnostic servers (e.g. csharp-ls), send the pull request immediately
                // instead of relying on push notifications that they don't emit.
                if lsp::uses_pull_diagnostics(&lang) {
                    client.request_pull_diagnostics(&file_uri, 25000);
                }
            }
        } // lock dropped here!

        // Wait dynamically for compiler diagnostics to be published.
        // Swift (sourcekit-lsp) and Kotlin must build/index the package first,
        // which takes much longer than the normal 3s on Android.
        if client_found && !lsp::uses_pull_diagnostics(&lang) {
            let wait_ms = if lsp::is_slow_indexing_lang(&lang) {
                lsp::slow_lsp_wait_millis()
            } else {
                3000
            };
            let start_time = std::time::Instant::now();
            let mut updated = false;
            while start_time.elapsed() < std::time::Duration::from_millis(wait_ms) {
                {
                    let servers = servers_arc.lock().unwrap();
                    if let Some(client) = servers.get(&server_key) {
                        if client.get_diagnostics_version(&file_uri) > start_version {
                            updated = true;
                            break;
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            if !updated {
                println!(
                    "⚠️ Timeout waiting for diagnostics update for {} (waited {}ms)",
                    lang, wait_ms
                );
            }
        }

        // Scope 2: Retrieve current diagnostics
        {
            let mut servers = servers_arc.lock().unwrap();
            if let Some(client) = servers.get_mut(&server_key) {
                diagnostics = client.get_all_diagnostics(&project_dir);
            }
        }

        // csharp-ls BuildHost can't IPC on Android; fall back to `dotnet build`.
        if lang == "csharp" && diagnostics.is_empty() {
            diagnostics = csharp_build_diagnostics(&project_dir);
        }
    }

    Json(DiagnosticsResponse { diagnostics })
}
