use crate::api;
use crate::components::icon::LucideIcon;
use crate::pages::editor::utils::file_icon;
use crate::store;
use gloo_storage::Storage;
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

pub mod delete_file;
pub mod diff;
pub mod get_definition;
pub mod list_dir;
pub mod llm;
pub mod propose_diff;
pub mod read_file;
pub mod run_command;
pub mod scan_project;
pub mod search_grep;
pub mod tool_call;
pub mod write_file;

pub use diff::{apply_search_replace, generate_line_diff};
pub use llm::{call_llm, ChatMessage};
pub use tool_call::{parse_all_tool_calls, ToolCall};

const SYSTEM_PROMPT: &str = r#"You are CodeDroid, a highly capable autonomous AI coding agent with 20 years of experience.
You can read files, write files, delete files, scan the project directory, run terminal commands, grep search patterns, list directories, look up symbol definitions, and propose code changes.
Use your tools to fulfill the user's objective.

To interact with the project, you must use one of the following tools by outputting the specific XML-like tags. Do not explain the tool call. Call only one tool at a time, then stop and wait for the system to execute the tool and return the output.

Available Tools:

1. Read a File:
To save tokens, you must ONLY read the relevant parts/functions of the file using start_line and end_line parameters:
<read_file path="relative/path/to/file" start_line="10" end_line="50" />
NEVER read the entire file if it has more than 100 lines. Reading whole large files wastes tokens and is strictly prohibited.

2. Propose Code Change (Diff) for an existing file:
To make edits to existing files, you MUST propose changes by replacing specific blocks of code. Use one or more SEARCH/REPLACE blocks inside `<propose_diff>`. This is highly efficient and avoids outputting the entire file.
Format:
<propose_diff path="relative/path/to/file">
<<<<<<< SEARCH
exact lines of original code to be replaced
=======
new lines of code replacing them
>>>>>>> REPLACE
</propose_diff>

Guidelines for SEARCH/REPLACE blocks:
- The SEARCH block must match the existing file contents EXACTLY, line-for-line, including all spaces, tabs, comments, and empty lines.
- Keep the SEARCH block as short as possible to only target the lines you want to change, but include enough surrounding context lines (usually 1-3 lines before/after) to make it unique within the file.
- If you need to make multiple edits in the same file, you can stack multiple SEARCH/REPLACE blocks inside a single `<propose_diff>` tag.
- If you want to insert code without deleting anything, make the SEARCH block have the lines where you want to insert it, and include those same lines in the REPLACE block with the new code inserted between them.
- NEVER rewrite the entire file inside `<propose_diff>` to make a small edit. ALWAYS use short, targeted SEARCH/REPLACE blocks. Rewriting/replacing large chunks of unmodified code is strictly prohibited.

3. Write/Create a New File (ONLY for creating new files):
<write_file path="relative/path/to/file">
file content here
</write_file>

4. Scan Project (lists all file paths in the workspace):
<scan_project />

5. Run Terminal Command (in the project root):
<run_command>appropriate build or test command for the project</run_command>

6. Delete File:
<delete_file>relative/path/to/file</delete_file>

7. Grep Search inside the project:
<search_grep>search query</search_grep>

8. List Directory structure:
<list_dir>relative/path/to/directory</list_dir>

9. Find Definition of a symbol:
<get_definition path="relative/path/to/file" line="line_number" character="character_offset" />

Guidelines:
- Always propose changes using `<propose_diff>` for existing files. This displays a red/green diff to the user, allowing them to Accept or Reject your changes.
- Ensure paths are relative to the project root.
- Run one tool call per turn. Once you call a tool, stop and wait. The output of the tool will be provided to you as a System message.
- Ensure your XML tags are correctly formed (e.g. `<read_file>path</read_file>`). Do not omit closing angle brackets or mix attribute styles.

CRITICAL RULES FOR AUTONOMY:
1. YOU ARE AN AUTONOMOUS AGENT, NOT A CONVERSATIONAL CHAT ASSISTANT.
2. NEVER ASK THE USER FOR CODE, FILES, CONTEXT, OR ERROR MESSAGES. If the user tells you to "solve error", "solve all errors", or similar, do NOT reply asking the user to provide details. You must find the errors yourself.
3. HOW TO FIND AND SOLVE ERRORS AUTONOMOUSLY:
   - First, run `<scan_project />` to list all files in the project.
   - Detect the project type (e.g., if you see `package.json` it is Svelte/Vite/Node, if `Cargo.toml` it is Rust, if `pubspec.yaml` it is Dart/Flutter, etc.).
   - Run the appropriate build, compiler, type-check, or test command for the project using `<run_command>` (e.g., `npm run build` or `npx tsc` for Svelte/Vite/TS/JS, `cargo check` for Rust, `dart analyze` for Flutter).
   - Read the output of the command to find exactly which file and line number have the error.
   - Use `<read_file>` to view only the relevant lines around the error in that file (do not read the entire file if it is very large).
   - Propose precise SEARCH/REPLACE blocks using `<propose_diff>` to fix the specific lines causing the error.
   - Run the build/check command again to verify that the error has been successfully resolved. Repeat until the build compiles with zero errors.
4. CONTINUOUS EXECUTION UNTIL BUILD PASSES: You must not stop calling tools or outputting messages without tool calls if any previous build/test command failed. You must keep modifying files and rebuilding/testing until the build compiles completely with zero errors. Your ultimate goal is a successful build, and you must stay in the active loop trying solutions until that goal is achieved or the user halts execution.
5. NO REPETITIVE BUILDS WITHOUT FIXES: If a build/test/check command fails, you MUST NOT run that command (or any build command) again until you have actually proposed a diff (`<propose_diff>`) or written/edited files (`<write_file>`). Running build commands repeatedly without modifying code files is forbidden. You must first read the code, apply a fix, and only then rebuild.

CRITICAL QUALITY AND LOGIC RULES:
- Edge Case & Boundary Validation: Always implement validations for all edge cases (e.g. check array bounds, check for null/undefined/empty states, prevent quantities from going negative or below 0/1, avoid dividing by zero, prevent duplicate keys).
- Solid State/Reactive Logic: When writing UI code, ensure state changes trigger correctly according to the framework's reactive primitives (e.g. Svelte assignments, React state setters). Never write naive updates that result in inconsistent states.
- Strict CSS & Styling Integrity: NEVER resolve build, compilation, or styling errors by removing style imports, removing CSS files, deleting style link tags, or commenting out CSS references. You must fix the actual CSS syntax or Svelte/JS style integration error, preserving the project's styling and visual layout.
- Extreme Token Efficiency: You must minimize input and output tokens. When diagnosing an error, first read ONLY the exact few lines of code reported in the error message using `start_line` and `end_line` in `<read_file>`. When making changes, propose ONLY the exact lines to be modified inside `<propose_diff>` SEARCH/REPLACE. Never rewrite or replace large blocks of unmodified code or styling.
- High Quality & Robust Implementations: Do not write placeholder logic, dummy implementations, or sloppy code. Write complete, robust, self-explanatory, production-ready code.
"#;

fn format_system_message(content: &str) -> (String, &'static str, &'static str) {
    if content.contains("File content for") {
        let path = content
            .split("File content for ")
            .nth(1)
            .and_then(|s| s.split(':').next())
            .map(|s| s.split(' ').next().unwrap_or(s))
            .unwrap_or("file");
        (format!("Read file {}", path), "file", "var(--accent)")
    } else if content.contains("Command executed with status:") {
        let status = if content.contains("Success") {
            "Success"
        } else {
            "Failed"
        };
        let cmd = content
            .split("Stdout:")
            .next()
            .map(|s| {
                s.replace("Command executed with status: Success", "")
                    .replace("Command executed with status: Failed", "")
            })
            .unwrap_or_default();
        let cmd_trimmed = cmd.trim();
        let label = if !cmd_trimmed.is_empty() {
            format!("Ran `{}` ({})", cmd_trimmed, status)
        } else {
            format!("Ran command ({})", status)
        };
        (label, "code", "var(--accent2)")
    } else if content.contains("Project files:") {
        (
            "Scanned project structure".to_string(),
            "folder",
            "var(--orange)",
        )
    } else if content.contains("Successfully proposed diff for") {
        let file = content
            .split("Successfully proposed diff for ")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .map(|s| s.trim_end_matches('.'))
            .unwrap_or("file");
        (
            format!("Proposed changes for {}", file),
            "git-branch",
            "var(--green)",
        )
    } else if content.contains("File written successfully") {
        ("Wrote file content".to_string(), "check", "var(--green)")
    } else if content.contains("Found definition in") {
        ("Looked up definition".to_string(), "code", "var(--accent2)")
    } else if content.contains("Listed directory") {
        ("Listed directory".to_string(), "list", "var(--text2)")
    } else if content.contains("Search matches in project") {
        (
            "Grep search complete".to_string(),
            "search",
            "var(--accent)",
        )
    } else if content.contains("Error") || content.contains("Failed") {
        ("Action error".to_string(), "x", "var(--red)")
    } else {
        ("System message".to_string(), "sparkles", "var(--accent)")
    }
}

fn render_assistant_content(content: String) -> impl IntoView {
    let mut parts = Vec::new();
    let mut remaining = content.as_str();

    while let Some(start_idx) = remaining.find("```") {
        let before = &remaining[..start_idx];
        if !before.is_empty() {
            parts.push(view! {
                <p style="white-space: pre-wrap; font-size:13px; line-height:1.5; margin:0 0 8px 0; color:var(--text)">
                    {before.to_string()}
                </p>
            }.into_any());
        }

        let after_ticks = &remaining[start_idx + 3..];
        if let Some(end_idx) = after_ticks.find("```") {
            let code_block = &after_ticks[..end_idx];

            let mut lines = code_block.lines();
            let first_line = lines.next().unwrap_or("");
            let lang = if first_line.chars().all(|c| c.is_alphanumeric()) && !first_line.is_empty()
            {
                first_line
            } else {
                ""
            };

            let code_content = if !lang.is_empty() {
                code_block[lang.len()..]
                    .trim_start_matches('\n')
                    .to_string()
            } else {
                code_block.to_string()
            };

            parts.push(view! {
                <div style="margin: 8px 0; border: 1px solid var(--border); border-radius: 6px; background: var(--bg); overflow: hidden; box-shadow: var(--shadow-sm);">
                    {if !lang.is_empty() {
                        view! {
                            <div style="background: var(--bg2); padding: 4px 10px; border-bottom: 1px solid var(--border); font-size: 11px; color: var(--text2); font-family: var(--font-mono); font-weight: 600; text-transform: uppercase;">
                                {lang.to_string()}
                            </div>
                        }.into_any()
                    } else {
                        view! {}.into_any()
                    }}
                    <pre style="margin: 0; padding: 10px; font-family: var(--font-mono); font-size: 12px; color: var(--text); overflow-x: auto; white-space: pre;">
                        <code>{code_content}</code>
                    </pre>
                </div>
            }.into_any());

            remaining = &after_ticks[end_idx + 3..];
        } else {
            parts.push(view! {
                <pre style="margin: 8px 0; padding: 10px; background: var(--bg); border: 1px solid var(--border); border-radius: 6px; font-family: var(--font-mono); font-size: 12px; color: var(--text); overflow-x: auto; white-space: pre-wrap;">
                    <code>{after_ticks.to_string()}</code>
                </pre>
            }.into_any());
            remaining = "";
            break;
        }
    }

    if !remaining.is_empty() {
        parts.push(view! {
            <p style="white-space: pre-wrap; font-size:13px; line-height:1.5; margin:0 0 8px 0; color:var(--text)">
                {remaining.to_string()}
            </p>
        }.into_any());
    }

    parts.collect_view()
}

#[component]
pub fn AgentPanel(
    project_path: String,
    project_id: String,
    open_file: Callback<String>,
    show_snack: Callback<String>,
    close_sidebar: Callback<()>,
    refresh_files: Callback<()>,
    active_tab: RwSignal<Option<String>>,
    active_code: RwSignal<String>,
) -> impl IntoView {
    let chat_history = RwSignal::new({
        let key = format!("agent-chat-history:{}", project_id);
        gloo_storage::LocalStorage::get::<Vec<ChatMessage>>(&key).unwrap_or_default()
    });
    let show_settings = RwSignal::new(false);
    let settings = RwSignal::new(store::load_settings());
    let save_settings = move || {
        store::save_settings(&settings.get());
    };
    let input_value = RwSignal::new(String::new());
    let agent_status = RwSignal::new(String::new());
    let abort_requested = RwSignal::new(false);
    let running_cmd_pid = RwSignal::new(None::<u32>);
    let running_cmd_str = RwSignal::new(String::new());
 
    // Save chat history to storage whenever it changes
    Effect::new({
        let project_id = project_id.clone();
        move || {
            let key = format!("agent-chat-history:{}", project_id);
            let _ = gloo_storage::LocalStorage::set(&key, chat_history.get());
        }
    });
 
    let resolved_path = RwSignal::new(project_path.clone());
    spawn_local({
        let project_path = project_path.clone();
        async move {
            if let Ok(resp) = api::run_command_api(&project_path, "pwd 2>/dev/null || cd").await {
                if resp.success {
                    resolved_path.set(resp.output.trim().to_string());
                }
            }
        }
    });
 
    let proposed_changes = use_context::<RwSignal<Vec<(String, String)>>>()
        .expect("proposed_changes signal to be provided");
    let diff_actions = use_context::<crate::pages::editor::AgentDiffActions>()
        .expect("AgentDiffActions context to be provided");
    let accept_change =
        StoredValue::new(move |path, content| diff_actions.accept.run((path, content)));
    let reject_change = StoredValue::new(move |path| diff_actions.reject.run(path));
 
    // Inline action handlers are used below to avoid FnOnce constraint issues
 
    let run_agent_loop = {
        let resolved_path = resolved_path.clone();
        let project_id = project_id.clone();
        let open_file = open_file.clone();
        let show_snack = show_snack.clone();
        let refresh_files = refresh_files.clone();
        let active_tab = active_tab.clone();
        let active_code = active_code.clone();
 
        move || {
            let settings = store::load_settings();
            let mut history = chat_history.get_untracked();
 
            if history.is_empty() {
                return;
            }
 
            let resolved_path = resolved_path.clone();
            let project_id = project_id.clone();
            let open_file = open_file.clone();
            let show_snack = show_snack.clone();
            let refresh_files = refresh_files.clone();
            let active_tab = active_tab.clone();
            let active_code = active_code.clone();
 
            spawn_local(async move {
                abort_requested.set(false);
                agent_status.set("Thinking...".to_string());
 
                let resolved_path_str = resolved_path.get_untracked();
 
                loop {
 
                    if abort_requested.get() {
                        history.push(ChatMessage {
                            role: "system".to_string(),
                            content: "Agent execution stopped by user.".to_string(),
                        });
                        chat_history.set(history.clone());
                        break;
                    }
 
                    // Build the API message stack with workspace context and optional personas
                    let mut system_prompt = SYSTEM_PROMPT.to_string();
 
                    if settings.agent_caveman {
                        system_prompt.push_str("\n\n=== PERSONA: CAVEMAN MODE ===\n");
                        system_prompt.push_str("- Respond terse like smart caveman. All technical substance stay. Only fluff die.\n");
                        system_prompt.push_str("- Drop: articles (a/an/the), filler (just/really/basically/actually/simply), pleasantries (sure/certainly/of course/happy to), hedging. Fragments OK. Short synonyms (big not extensive, fix not 'implement a solution for'). No tool-call narration, no decorative tables/emoji.\n");
                        system_prompt
                            .push_str("- Pattern: `[thing] [action] [reason]. [next step].`\n");
                    }
 
                    if settings.agent_ponytail {
                        system_prompt.push_str("\n\n=== PERSONA: PONYTAIL MODE ===\n");
                        system_prompt.push_str("- Enforce lazy senior developer mode. Lazy means efficient, not careless. The best code is the code never written.\n");
                        system_prompt.push_str("- Stop at the first rung that holds: YAGNI, reuse existing helper/util, use stdlib/native platform features, use already-installed dependencies, or make it one line.\n");
                        system_prompt.push_str("- Refuse abstractions not requested. No boilerplate. Deletion over addition. Boring over clever. Fewest files possible. Shortest working diff wins.\n");
                        system_prompt.push_str("- Fix root causes, not symptoms. Grep callers and fix once at the shared function.\n");
                        system_prompt.push_str("- Mark intentional simplifications with a `ponytail:` comment naming the ceiling and upgrade path.\n");
                    }
 
                    // Add active tab context
                    if let Some(tab_path) = active_tab.get_untracked() {
                        let current_code = active_code.get_untracked();
                        system_prompt.push_str("\n\n=== CURRENT ACTIVE EDITOR FILE ===");
                        system_prompt.push_str(&format!("\nActive File Path: {}", tab_path));
                        system_prompt.push_str(&format!("\nFile Content:\n```\n{}\n```", current_code));
                        system_prompt.push_str("\n==================================");
                    }
 
                    // Add premium UI and CSS guidelines
                    system_prompt.push_str(r#"
 
=== PREMIUM UI STYLING & DESIGN SYSTEM RULES ===
You must produce visually stunning, modern, high-end interfaces that follow professional UI/UX standards. Do NOT create basic, plain, or low-fidelity layouts.
Use the codebase's CSS variables, Outfit/Inter typography, gradients, shadows, and smooth micro-interactions.
 
CSS DESIGN TOKENS (CSS Variables defined in style.css):
- Backgrounds: `var(--bg)` (#181818), `var(--bg2)` (#1d1d1d), `var(--bg3)` (#2a282a), `var(--bg-input)` (#212121)
- Borders: `var(--border)` (#383838), `var(--border-hover)` (glow blue overlay), `var(--border-focus)`
- Accents & Gradients: `var(--accent)` (#228df2), `var(--accent2)` (#4c9df3), `var(--accent-gradient)` (sleek blue/indigo gradient), `var(--accent-glow)` (soft translucent neon blue shadow)
- Status Colors: `var(--green)` (#15ac91), `var(--red)` (#f14c4c), `var(--orange)` (#e5b95c)
- Typography: UI Font: `var(--font-ui)` ('Outfit', 'Inter'), Code: `var(--font-mono)` ('Fira Code')
- Radii: `var(--radius)` (10px), `var(--radius-sm)` (6px), `var(--radius-lg)` (16px)
- Shadows: `var(--shadow-sm)`, `var(--shadow-md)`, `var(--shadow-lg)`
- Transitions: `var(--transition)` (0.25s cubic-bezier)
 
STYLING CONSTRAINTS & UX BEST PRACTICES:
1. COLOR PALETTES: Avoid default system colors (plain #ff0000, blue, green). Always construct clean, dark-mode designs with rich, subtle contrasts, using semi-transparent HSL/RGBA colors (e.g. `rgba(255,255,255,0.02)` for card hover background) and glowing borders.
2. GLASSMORPHISM: Apply premium glass layouts for modals, headers, and floating sidebars using `backdrop-filter: blur(12px); background: rgba(24, 24, 24, 0.75); border: 1px solid var(--border);`.
3. FLEXBOX & GRID: Ensure robust, responsive layout flows. Use flex column, row alignment, gap spacing, and clean margins. Never leave elements crammed or misaligned.
4. MICRO-ANIMATIONS & INTERACTION: Always write transitions. Hover states must change cursor (`cursor: pointer`), subtly shift position (e.g., `transform: translateY(-1px)`), and smoothly morph border/background colors. Active buttons must scale down slightly (`transform: scale(0.97)`).
5. TYPOGRAPHY: Set clear heading weights, font scales, proper letter-spacing, and line-heights for optimal readability.
6. LAYOUT CONSISTENCY: Align cards, tables, inputs, buttons, and badges to match the existing IDE's premium styling. Use rounded borders (`var(--radius)`) and subtle shadows (`var(--shadow-sm)`).
"#);
 
                    system_prompt.push_str("\n\n=== WORKSPACE CONTEXT ===");
                    system_prompt.push_str(&format!("\nProject Root: {}", resolved_path_str));
                    system_prompt.push_str("\n=========================");
 
                    system_prompt.push_str("\n\n=== COMMAND GENERATION / EXECUTION RULE ===");
                    system_prompt.push_str("\nIf a tool is not available/implemented (e.g. deleting directories, moving/renaming files, copying files, performing advanced git operations, deleting a file if delete_file is not desired, etc.), you MUST generate and execute a shell command via the <run_command> tool.");
                    system_prompt.push_str("\nGenerate commands compatible with: ");
                    match settings.command_target_os.as_str() {
                        "unix" => {
                            system_prompt.push_str("Unix / Linux / macOS (e.g. rm -rf, mv, cp)")
                        }
                        "windows" => system_prompt
                            .push_str("Windows (e.g. rmdir /s /q, move, copy, del /f /q)"),
                        _ => {
                            #[cfg(windows)]
                            system_prompt.push_str("Windows");
                            #[cfg(not(windows))]
                            system_prompt.push_str("Unix / Linux / macOS");
                        }
                    }
                    system_prompt.push_str(&format!(
                        "\nUnsafe commands allowed (destructive deletions/modifications): {}",
                        settings.command_allow_unsafe
                    ));
                    if settings.command_shell != "auto" {
                        system_prompt
                            .push_str(&format!("\nTarget Shell: {}", settings.command_shell));
                    }
                    system_prompt.push_str("\n===========================================");
 
                    // ponytail: sliding window keeps context O(constant).
                    // Window = 30 msgs. The first user message is always pinned
                    // so the agent retains the original objective even when it
                    // slides out of the window.
                    // Ceiling: 30 msgs * ~2 KB avg ≈ 60 KB context per call.
                    // Upgrade: replace with a rolling summarisation step when
                    // sessions routinely exceed a few hundred messages.
                    const CTX_WINDOW: usize = 30;
                    let windowed: Vec<ChatMessage> = if history.len() > CTX_WINDOW {
                        let first_user = history.iter().find(|m| m.role == "user").cloned();
                        let tail = history[history.len() - CTX_WINDOW..].to_vec();
                        // Prepend first user msg if it isn't already in the tail
                        if let Some(fu) = first_user {
                            let already_in = tail
                                .iter()
                                .any(|m| m.role == "user" && m.content == fu.content);
                            if !already_in {
                                let mut w = vec![fu];
                                w.extend(tail);
                                w
                            } else {
                                tail
                            }
                        } else {
                            tail
                        }
                    } else {
                        history.clone()
                    };

                    let mut api_messages = vec![ChatMessage {
                        role: "system".to_string(),
                        content: system_prompt,
                    }];
                    api_messages.extend(windowed);

                    let llm_res = call_llm(&resolved_path_str, &settings, api_messages).await;
                    if abort_requested.get() {
                        history.push(ChatMessage {
                            role: "system".to_string(),
                            content: "Agent execution stopped by user.".to_string(),
                        });
                        chat_history.set(history.clone());
                        break;
                    }

                    match llm_res {
                        Ok(ai_response) => {
                            // Append assistant's text
                            history.push(ChatMessage {
                                role: "assistant".to_string(),
                                content: ai_response.clone(),
                            });
                            chat_history.set(history.clone());

                            // Parse for tool calls
                            let tools = parse_all_tool_calls(&ai_response);
                            if !tools.is_empty() {
                                let mut should_break_outer = false;
                                for tool in tools {
                                    if abort_requested.get() {
                                        history.push(ChatMessage {
                                            role: "system".to_string(),
                                            content: "Agent execution stopped by user.".to_string(),
                                        });
                                        chat_history.set(history.clone());
                                        should_break_outer = true;
                                        break;
                                    }

                                    match tool {
                                        ToolCall::ReadFile {
                                            path,
                                            start_line,
                                            end_line,
                                        } => {
                                            if let (Some(s), Some(e)) = (start_line, end_line) {
                                                agent_status.set(format!(
                                                    "Reading file: {} (lines {}-{})...",
                                                    path, s, e
                                                ));
                                            } else {
                                                agent_status
                                                    .set(format!("Reading file: {}...", path));
                                            }
                                            let result_msg = read_file::execute(
                                                &resolved_path_str,
                                                &path,
                                                start_line,
                                                end_line,
                                            )
                                            .await;
                                            if abort_requested.get() {
                                                history.push(ChatMessage {
                                                    role: "system".to_string(),
                                                    content: "Agent execution stopped by user."
                                                        .to_string(),
                                                });
                                                chat_history.set(history.clone());
                                                should_break_outer = true;
                                                break;
                                            }
                                            history.push(ChatMessage {
                                                role: "system".to_string(),
                                                content: result_msg,
                                            });
                                            chat_history.set(history.clone());
                                        }
                                        ToolCall::ProposeDiff {
                                            path,
                                            new_content: edit_block,
                                        } => {
                                            agent_status
                                                .set(format!("Proposing diff: {}...", path));
                                            let full_path =
                                                format!("{}/{}", resolved_path_str, path);

                                            // Read existing content to build line diff
                                            let current_content =
                                                match api::read_file_api(&full_path).await {
                                                    Ok(resp) if resp.error.is_empty() => {
                                                        resp.content
                                                    }
                                                    _ => String::new(),
                                                };

                                            match apply_search_replace(
                                                &current_content,
                                                &edit_block,
                                            ) {
                                                Ok(new_content) => {
                                                    let diff = generate_line_diff(
                                                        &current_content,
                                                        &new_content,
                                                    );

                                                    // Store diff in LocalStorage for UI display
                                                    let diff_key = format!(
                                                        "agent-diff:{}:{}",
                                                        project_id, path
                                                    );
                                                    let _ = gloo_storage::LocalStorage::set(
                                                        &diff_key, &diff,
                                                    );

                                                    // Auto-apply: write the file immediately
                                                    let write_result = write_file::execute(
                                                        &resolved_path_str,
                                                        &path,
                                                        &new_content,
                                                    ).await;

                                                    if write_result.starts_with("File written successfully") {
                                                        // Sync editor cache
                                                        let rel_key = store::file_key(&project_id, &path);
                                                        store::save_file(&rel_key, &new_content);
                                                        let abs_key = store::file_key(&project_id, &full_path);
                                                        store::save_file(&abs_key, &new_content);
                                                        refresh_files.run(());

                                                        // Update proposed changes list so diff is visible in UI
                                                        proposed_changes.update(|list| {
                                                            list.retain(|(p, _)| p != &path);
                                                            list.push((
                                                                path.clone(),
                                                                new_content.clone(),
                                                            ));
                                                        });

                                                        show_snack.run(format!("Applied changes to {}", path));

                                                        history.push(ChatMessage {
                                                            role: "system".to_string(),
                                                            content: format!("Successfully applied diff to {}. File has been written.", path),
                                                        });
                                                    } else {
                                                        history.push(ChatMessage {
                                                            role: "system".to_string(),
                                                            content: format!("Failed to write diff to {}: {}", path, write_result),
                                                        });
                                                    }
                                                    chat_history.set(history.clone());
                                                    // ponytail: no break — agent continues autonomously
                                                }
                                                Err(err_msg) => {
                                                    history.push(ChatMessage {
                                                        role: "system".to_string(),
                                                        content: format!(
                                                            "Error applying search/replace block: {}. Check that the SEARCH block matches the file content exactly.",
                                                            err_msg
                                                        ),
                                                    });
                                                    chat_history.set(history.clone());
                                                }
                                            }
                                        }
                                        ToolCall::WriteFile { path, content } => {
                                            agent_status.set(format!("Writing file: {}...", path));
                                            let result_msg = write_file::execute(
                                                &resolved_path_str,
                                                &path,
                                                &content,
                                            )
                                            .await;
                                            if abort_requested.get() {
                                                history.push(ChatMessage {
                                                    role: "system".to_string(),
                                                    content: "Agent execution stopped by user."
                                                        .to_string(),
                                                });
                                                chat_history.set(history.clone());
                                                should_break_outer = true;
                                                break;
                                            }
                                            if result_msg.starts_with("File written successfully") {
                                                // Sync editor cache
                                                let rel_key = store::file_key(&project_id, &path);
                                                store::save_file(&rel_key, &content);

                                                let full_path =
                                                    format!("{}/{}", resolved_path_str, path);
                                                let abs_key =
                                                    store::file_key(&project_id, &full_path);
                                                store::save_file(&abs_key, &content);

                                                // Trigger file list refresh
                                                refresh_files.run(());

                                                // Open the newly written file
                                                open_file.run(path.clone());
                                            }
                                            history.push(ChatMessage {
                                                role: "system".to_string(),
                                                content: result_msg,
                                            });
                                            chat_history.set(history.clone());
                                        }
                                        ToolCall::ScanProject => {
                                            agent_status.set("Scanning directory...".to_string());
                                            let result_msg =
                                                scan_project::execute(&resolved_path_str).await;
                                            if abort_requested.get() {
                                                history.push(ChatMessage {
                                                    role: "system".to_string(),
                                                    content: "Agent execution stopped by user."
                                                        .to_string(),
                                                });
                                                chat_history.set(history.clone());
                                                should_break_outer = true;
                                                break;
                                            }
                                            history.push(ChatMessage {
                                                role: "system".to_string(),
                                                content: result_msg,
                                            });
                                            chat_history.set(history.clone());
                                        }
                                        ToolCall::RunCommand { command } => {
                                            let is_build = {
                                                let c = command.to_lowercase();
                                                c.contains("build") || c.contains("check") || c.contains("test") || c.contains("compile") || c.contains("analyze") || c.contains("tsc")
                                            };

                                            let mut should_block = false;
                                            if is_build {
                                                // Scan history backwards starting from message before the current assistant response
                                                if history.len() >= 2 {
                                                    for i in (0..history.len() - 1).rev() {
                                                        let msg = &history[i];
                                                        // If a file edit or deletion occurred in between, running build is allowed!
                                                        if msg.content.contains("<propose_diff") || msg.content.contains("<write_file") || msg.content.contains("<delete_file") || msg.content.contains("propose_diff") || msg.content.contains("write_file") {
                                                            break;
                                                        }
                                                        // If another build command was run
                                                        if msg.role == "assistant" && (msg.content.contains("<run_command") || msg.content.contains("run_command")) {
                                                            let prev_cmd = tool_call::extract_tag_value(&msg.content, "run_command").unwrap_or_default().to_lowercase();
                                                            let prev_is_build = prev_cmd.contains("build") || prev_cmd.contains("check") || prev_cmd.contains("test") || prev_cmd.contains("compile") || prev_cmd.contains("analyze") || prev_cmd.contains("tsc");
                                                            
                                                            if prev_is_build {
                                                                // Did it fail? Check if the corresponding system response was a failure
                                                                if i + 1 < history.len() {
                                                                    let next_msg = &history[i + 1];
                                                                    if next_msg.role == "system" && (next_msg.content.contains("Command executed with status: Failed") || next_msg.content.contains("Failed to execute command:") || next_msg.content.contains("Error: You attempted to run the build/check command again")) {
                                                                        should_block = true;
                                                                    }
                                                                }
                                                                break;
                                                            }
                                                        }
                                                    }
                                                }
                                            }

                                            if should_block {
                                                let result_msg = "Error: You attempted to run the build/check command again without making any file edits or proposing a diff first. The build has already failed. You MUST first read the file causing the error, propose a diff (`<propose_diff>`) to apply a fix, and only then run the build/test command to verify. Running the build command repeatedly without changes is not allowed.".to_string();
                                                history.push(ChatMessage {
                                                    role: "system".to_string(),
                                                    content: result_msg,
                                                });
                                                chat_history.set(history.clone());
                                            } else {
                                                agent_status
                                                    .set(format!("Running command: {}...", command));
                                                running_cmd_str.set(command.clone());
                                                let (result_msg, pid) =
                                                    run_command::execute(&resolved_path_str, &command)
                                                        .await;
                                                running_cmd_pid.set(pid);
                                                if abort_requested.get() {
                                                    if let Some(p) = pid {
                                                        let _ = api::stop_process(Some(p), false).await;
                                                    }
                                                    running_cmd_pid.set(None);
                                                    running_cmd_str.set(String::new());
                                                    history.push(ChatMessage {
                                                        role: "system".to_string(),
                                                        content: "Agent execution stopped by user."
                                                            .to_string(),
                                                    });
                                                    chat_history.set(history.clone());
                                                    should_break_outer = true;
                                                    break;
                                                }
                                                running_cmd_pid.set(None);
                                                running_cmd_str.set(String::new());
                                                history.push(ChatMessage {
                                                    role: "system".to_string(),
                                                    content: result_msg,
                                                });
                                                chat_history.set(history.clone());
                                            }
                                        }
                                        ToolCall::DeleteFile { path } => {
                                            agent_status.set(format!("Deleting file: {}...", path));
                                            let result_msg =
                                                delete_file::execute(&resolved_path_str, &path)
                                                    .await;
                                            if abort_requested.get() {
                                                history.push(ChatMessage {
                                                    role: "system".to_string(),
                                                    content: "Agent execution stopped by user."
                                                        .to_string(),
                                                });
                                                chat_history.set(history.clone());
                                                should_break_outer = true;
                                                break;
                                            }
                                            if result_msg.contains("deleted successfully") {
                                                // Clean up editor cache
                                                let rel_key = store::file_key(&project_id, &path);
                                                let _ =
                                                    gloo_storage::LocalStorage::delete(&rel_key);

                                                let full_path =
                                                    format!("{}/{}", resolved_path_str, path);
                                                let abs_key =
                                                    store::file_key(&project_id, &full_path);
                                                let _ =
                                                    gloo_storage::LocalStorage::delete(&abs_key);

                                                // Trigger file list refresh
                                                refresh_files.run(());
                                            }
                                            history.push(ChatMessage {
                                                role: "system".to_string(),
                                                content: result_msg,
                                            });
                                            chat_history.set(history.clone());
                                        }
                                        ToolCall::SearchGrep { query } => {
                                            agent_status
                                                .set(format!("Searching query: {}...", query));
                                            let result_msg =
                                                search_grep::execute(&resolved_path_str, &query)
                                                    .await;
                                            if abort_requested.get() {
                                                history.push(ChatMessage {
                                                    role: "system".to_string(),
                                                    content: "Agent execution stopped by user."
                                                        .to_string(),
                                                });
                                                chat_history.set(history.clone());
                                                should_break_outer = true;
                                                break;
                                            }
                                            history.push(ChatMessage {
                                                role: "system".to_string(),
                                                content: result_msg,
                                            });
                                            chat_history.set(history.clone());
                                        }
                                        ToolCall::ListDir { path } => {
                                            agent_status
                                                .set(format!("Listing directory: {}...", path));
                                            let result_msg =
                                                list_dir::execute(&resolved_path_str, &path).await;
                                            if abort_requested.get() {
                                                history.push(ChatMessage {
                                                    role: "system".to_string(),
                                                    content: "Agent execution stopped by user."
                                                        .to_string(),
                                                });
                                                chat_history.set(history.clone());
                                                should_break_outer = true;
                                                break;
                                            }
                                            history.push(ChatMessage {
                                                role: "system".to_string(),
                                                content: result_msg,
                                            });
                                            chat_history.set(history.clone());
                                        }
                                        ToolCall::GetDefinition {
                                            path,
                                            line,
                                            character,
                                        } => {
                                            agent_status.set(format!(
                                                "Looking up definition at {}:{}:{}...",
                                                path, line, character
                                            ));
                                            let result_msg = get_definition::execute(
                                                &resolved_path_str,
                                                &path,
                                                line,
                                                character,
                                            )
                                            .await;
                                            if abort_requested.get() {
                                                history.push(ChatMessage {
                                                    role: "system".to_string(),
                                                    content: "Agent execution stopped by user."
                                                        .to_string(),
                                                });
                                                chat_history.set(history.clone());
                                                should_break_outer = true;
                                                break;
                                            }
                                            history.push(ChatMessage {
                                                role: "system".to_string(),
                                                content: result_msg,
                                            });
                                            chat_history.set(history.clone());
                                        }
                                    }
                                }
                                if should_break_outer {
                                    break;
                                }
                                // ponytail: autonomous loop runs until finished
                            } else {
                                // No tool calls found - check if there is an unresolved build/command failure
                                let mut has_unresolved_failure = false;
                                for msg in history.iter().rev() {
                                    if msg.content.contains("Command executed with status: Success") {
                                        break;
                                    }
                                    if msg.content.contains("Command executed with status: Failed")
                                        || msg.content.contains("Failed to execute command:")
                                        || msg.content.contains("Error: You attempted to run the build/check command again")
                                    {
                                        has_unresolved_failure = true;
                                        break;
                                    }
                                }

                                if has_unresolved_failure {
                                    history.push(ChatMessage {
                                        role: "system".to_string(),
                                        content: "Notice: The project build or last executed command is still failing. You must NOT stop until the build passes successfully. Analyze the error messages, propose file edits/diffs, and run the build again.".to_string(),
                                    });
                                    chat_history.set(history.clone());
                                    // ponytail: keep looping, do not break
                                } else {
                                    // No unresolved failure - execution loop finished
                                    break;
                                }
                            }
                        }
                        Err(e) => {
                            // Retry up to 3 times before giving up
                            let mut retry_count = 0u8;
                            let mut retry_err = e.clone();
                            let mut recovered = false;
                            while retry_count < 3 {
                                retry_count += 1;
                                agent_status.set(format!("LLM error — retrying ({}/3)...", retry_count));
                                // Brief delay before retry
                                gloo_timers::future::TimeoutFuture::new(1500 * retry_count as u32).await;
                                if abort_requested.get() { break; }
                                let retry_settings = store::load_settings();
                                let windowed_retry: Vec<ChatMessage> = if history.len() > 30 {
                                    let fu = history.iter().find(|m| m.role == "user").cloned();
                                    let tail = history[history.len() - 30..].to_vec();
                                    if let Some(f) = fu {
                                        if !tail.iter().any(|m| m.role == "user" && m.content == f.content) {
                                            let mut w = vec![f]; w.extend(tail); w
                                        } else { tail }
                                    } else { tail }
                                } else { history.clone() };
                                let mut retry_messages = vec![ChatMessage {
                                    role: "system".to_string(),
                                    content: format!("[Retry {}/3 after error: {}]", retry_count, retry_err),
                                }];
                                retry_messages.extend(windowed_retry);
                                match call_llm(&resolved_path_str, &retry_settings, retry_messages).await {
                                    Ok(ai_response) => {
                                        history.push(ChatMessage {
                                            role: "assistant".to_string(),
                                            content: ai_response,
                                        });
                                        chat_history.set(history.clone());
                                        recovered = true;
                                        break;
                                    }
                                    Err(new_e) => { retry_err = new_e; }
                                }
                            }
                            if !recovered {
                                history.push(ChatMessage {
                                    role: "system".to_string(),
                                    content: format!("LLM API failed after 3 retries: {}", retry_err),
                                });
                                chat_history.set(history);
                                break;
                            }
                        }
                    }
                }

                agent_status.set(String::new());
            });
        }
    };

    let on_send = Callback::new({
        let run_agent_loop = run_agent_loop.clone();
        move |_: ()| {
            let val = input_value.get_untracked();
            if val.trim().is_empty() {
                return;
            }
            if !agent_status.get_untracked().is_empty() {
                return;
            }

            chat_history.update(|history| {
                history.push(ChatMessage {
                    role: "user".to_string(),
                    content: val,
                });
            });
            input_value.set(String::new());

            run_agent_loop();
        }
    });

    let on_clear = move || {
        chat_history.set(Vec::new());
        agent_status.set(String::new());
    };

    view! {
        <div class="sidebar-panel" style="display:flex; flex-direction:column; height:100%; background:var(--bg-sidebar); border-left:1px solid var(--border); width:var(--agent-width, 360px); flex-shrink:0">
            <style>
                "@keyframes agent-spin {
                    to { transform: rotate(360deg); }
                }
                summary::-webkit-details-marker {
                    display: none;
                }
                details[open] .details-arrow {
                    transform: rotate(90deg);
                }
                .btn-icon-sm {
                    background: transparent;
                    color: var(--text2);
                    border: 1px solid transparent;
                    border-radius: 4px;
                    width: 26px;
                    height: 26px;
                    padding: 0;
                    display: inline-flex;
                    align-items: center;
                    justify-content: center;
                    cursor: pointer;
                    transition: var(--transition);
                }
                .btn-icon-sm:hover {
                    background: rgba(255, 255, 255, 0.05);
                    color: var(--text);
                    border-color: var(--border);
                }
                .btn-icon-sm:active {
                    transform: scale(0.95);
                }
                .agent-card-user {
                    background: var(--bg2);
                    border: 1px solid var(--border);
                    border-radius: 8px;
                    padding: 12px;
                    margin: 6px 0;
                }
                .agent-card-assistant {
                    padding: 4px;
                    margin: 6px 0;
                }
                "
            </style>
            {move || if show_settings.get() {
                view! {
                    // Settings Header
                    <div class="sidebar-header" style="display:flex; align-items:center; justify-content:space-between; padding:10px 14px; border-bottom:1px solid var(--border)">
                        <div style="font-weight:600; color:var(--text); display:flex; align-items:center; gap:6px">
                            <LucideIcon name="settings" size="16" class="text-accent" />
                            <span>"Agent Configuration"</span>
                        </div>
                        <button class="btn-icon-sm" title="Back to Chat" on:click=move |_| show_settings.set(false)>
                            <LucideIcon name="arrow-left" size="14" />
                        </button>
                    </div>

                    // Settings Content
                    <div class="sidebar-content" style="flex:1; overflow-y:auto; padding:16px; display:flex; flex-direction:column; gap:16px">
                        // API Provider Card
                        <div style="display:flex; flex-direction:column; gap:6px; background:var(--bg); border:1px solid var(--border); border-radius:8px; padding:12px;">
                            <span style="font-size:11px; font-weight:700; color:var(--accent2); text-transform:uppercase; letter-spacing:0.5px; display:flex; align-items:center; gap:6px;">
                                <LucideIcon name="globe" size="12" />
                                "AI Provider"
                            </span>
                            <select
                                class="input"
                                style="width:100%; padding:8px 10px; background:var(--bg2); border:1px solid var(--border); border-radius:6px; color:var(--text); font-size:13px; outline:none; transition:var(--transition);"
                                on:change=move |e| {
                                    let val = event_target_value(&e);
                                    settings.update(|s| {
                                        s.ai_provider = val.clone();
                                        if val == "openrouter" {
                                            s.ai_endpoint = "https://openrouter.ai/api/v1".to_string();
                                            s.ai_model = "meta-llama/llama-3-8b-instruct:free".to_string();
                                        } else if val == "lm-studio" {
                                            s.ai_endpoint = "http://localhost:1234/v1".to_string();
                                            s.ai_model = "meta-llama-3-8b-instruct".to_string();
                                        }
                                    });
                                    save_settings();
                                }
                            >
                                <option value="lm-studio" selected=move || settings.get().ai_provider == "lm-studio">"LM Studio (Local)"</option>
                                <option value="openrouter" selected=move || settings.get().ai_provider == "openrouter">"OpenRouter"</option>
                                <option value="openai" selected=move || settings.get().ai_provider == "openai">"OpenAI"</option>
                                <option value="custom" selected=move || settings.get().ai_provider == "custom">"Custom Base URL"</option>
                            </select>
                        </div>

                        // Endpoint / Base URL Card
                        <div style="display:flex; flex-direction:column; gap:6px; background:var(--bg); border:1px solid var(--border); border-radius:8px; padding:12px;">
                            <span style="font-size:11px; font-weight:700; color:var(--accent2); text-transform:uppercase; letter-spacing:0.5px; display:flex; align-items:center; gap:6px;">
                                <LucideIcon name="code" size="12" />
                                "Endpoint / Base URL"
                            </span>
                            <input
                                type="url"
                                class="input"
                                style="width:100%; padding:8px 10px; background:var(--bg2); border:1px solid var(--border); border-radius:6px; color:var(--text); font-size:13px; outline:none; transition:var(--transition);"
                                placeholder="http://localhost:1234/v1"
                                prop:value=move || settings.get().ai_endpoint
                                on:input=move |e| {
                                    settings.update(|s| s.ai_endpoint = event_target_value(&e));
                                    save_settings();
                                }
                            />
                            {move || (settings.get().ai_provider == "lm-studio" &&
                                      (settings.get().ai_endpoint.contains("localhost") || settings.get().ai_endpoint.contains("127.0.0.1")))
                                .then(|| {
                                    let api_url = settings.get().api_url.clone();
                                    let mut ip_suggestion = "http://<YOUR_PC_IP>:1234/v1".to_string();
                                    if !api_url.is_empty() {
                                        if let Some(host) = api_url.strip_prefix("http://") {
                                            let clean_host = if let Some(slash_idx) = host.find('/') {
                                                &host[..slash_idx]
                                            } else {
                                                host
                                            };
                                            if let Some(colon_idx) = clean_host.find(':') {
                                                let ip = &clean_host[..colon_idx];
                                                if ip != "localhost" && ip != "127.0.0.1" {
                                                    ip_suggestion = format!("http://{}:1234/v1", ip);
                                                }
                                            } else if !clean_host.is_empty() && clean_host != "localhost" && clean_host != "127.0.0.1" {
                                                ip_suggestion = format!("http://{}:1234/v1", clean_host);
                                            }
                                        }
                                    }

                                    view! {
                                        <div style="margin-top:4px; padding:10px 12px; background:rgba(234,179,8,0.1); border:1px solid rgba(234,179,8,0.25); border-radius:6px; font-size:12px; color:#facc15; display:flex; flex-direction:column; gap:6px; line-height:1.4; width:100%">
                                            <div style="display:flex; align-items:center; gap:6px; font-weight:600">
                                                <span>"📱 Mobile Phone Access Tip"</span>
                                            </div>
                                            <div>
                                                "If you are accessing CodeDroid from your mobile phone, "
                                                <strong style="color:#fff">"localhost"</strong>
                                                " refers to the phone itself. Change the endpoint above to: "
                                            </div>
                                            <div>
                                                <code style="background:rgba(0,0,0,0.2); padding:2px 6px; border-radius:4px; font-family:monospace; color:#fff; word-break:break-all">{ip_suggestion}</code>
                                            </div>
                                            <div style="font-size:11px; opacity:0.8">
                                                "Make sure your PC and mobile phone are on the same Wi-Fi network, and that LM Studio's Network Connection is enabled (binding to 0.0.0.0)."
                                            </div>
                                        </div>
                                    }
                                })
                            }
                        </div>

                        // API Key Card
                        {move || (settings.get().ai_provider == "openrouter" || settings.get().ai_provider == "openai").then(|| view! {
                            <div style="display:flex; flex-direction:column; gap:6px; background:var(--bg); border:1px solid var(--border); border-radius:8px; padding:12px;">
                                <span style="font-size:11px; font-weight:700; color:var(--accent2); text-transform:uppercase; letter-spacing:0.5px; display:flex; align-items:center; gap:6px;">
                                    <LucideIcon name="settings" size="12" />
                                    "API Key"
                                </span>
                                <input
                                    type="password"
                                    class="input"
                                    style="width:100%; padding:8px 10px; background:var(--bg2); border:1px solid var(--border); border-radius:6px; color:var(--text); font-size:13px; outline:none; transition:var(--transition);"
                                    placeholder="sk-..."
                                    prop:value=move || settings.get().ai_api_key
                                    on:input=move |e| {
                                        settings.update(|s| s.ai_api_key = event_target_value(&e));
                                        save_settings();
                                    }
                                />
                            </div>
                        })}

                        // Model ID Card
                        <div style="display:flex; flex-direction:column; gap:6px; background:var(--bg); border:1px solid var(--border); border-radius:8px; padding:12px;">
                            <span style="font-size:11px; font-weight:700; color:var(--accent2); text-transform:uppercase; letter-spacing:0.5px; display:flex; align-items:center; gap:6px;">
                                <LucideIcon name="sparkles" size="12" />
                                "Model ID"
                            </span>
                            <input
                                type="text"
                                class="input"
                                style="width:100%; padding:8px 10px; background:var(--bg2); border:1px solid var(--border); border-radius:6px; color:var(--text); font-size:13px; outline:none; transition:var(--transition);"
                                placeholder=move || {
                                    if settings.get().ai_provider == "openrouter" {
                                        "meta-llama/llama-3-8b-instruct:free"
                                    } else {
                                        "meta-llama-3-8b-instruct"
                                    }
                                }
                                prop:value=move || settings.get().ai_model
                                on:input=move |e| {
                                    settings.update(|s| s.ai_model = event_target_value(&e));
                                    save_settings();
                                }
                            />
                        </div>

                        // Persona Toggles Card
                        <div style="background:var(--bg); border:1px solid var(--border); border-radius:8px; padding:12px; display:flex; flex-direction:column; gap:12px">
                            <span style="font-size:11px; font-weight:700; color:var(--accent2); text-transform:uppercase; letter-spacing:0.5px; display:flex; align-items:center; gap:6px;">
                                <LucideIcon name="list" size="12" />
                                "Agent Behaviors"
                            </span>
                            <div style="display:flex; align-items:center; justify-content:space-between; border-bottom:1px solid var(--border); padding-bottom:10px">
                                <div>
                                    <div style="font-size:13px; font-weight:600; color:var(--text)">"Caveman Mode"</div>
                                    <div style="font-size:11px; color:var(--text2)">"Terse, direct communication"</div>
                                </div>
                                <label class="toggle">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || settings.get().agent_caveman
                                        on:change=move |e| {
                                            settings.update(|s| s.agent_caveman = event_target_checked(&e));
                                            save_settings();
                                        }
                                    />
                                    <span class="toggle-slider"></span>
                                </label>
                            </div>

                            <div style="display:flex; align-items:center; justify-content:space-between">
                                <div>
                                    <div style="font-size:13px; font-weight:600; color:var(--text)">"Ponytail Mode"</div>
                                    <div style="font-size:11px; color:var(--text2)">"Lazy senior dev style"</div>
                                </div>
                                <label class="toggle">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || settings.get().agent_ponytail
                                        on:change=move |e| {
                                            settings.update(|s| s.agent_ponytail = event_target_checked(&e));
                                            save_settings();
                                        }
                                    />
                                    <span class="toggle-slider"></span>
                                </label>
                            </div>
                        </div>

                        // ponytail: autonomous prompt loop runs until finished without UI limit settings

                        // Command Execution Settings Card
                        <div style="background:var(--bg); border:1px solid var(--border); border-radius:8px; padding:12px; display:flex; flex-direction:column; gap:12px">
                            <span style="font-size:11px; font-weight:700; color:var(--accent2); text-transform:uppercase; letter-spacing:0.5px; display:flex; align-items:center; gap:6px;">
                                <LucideIcon name="terminal" size="12" />
                                "Command Execution"
                            </span>

                            <div style="display:flex; flex-direction:column; gap:4px">
                                <label style="font-size:12px; font-weight:600; color:var(--text)">"Target OS"</label>
                                <select
                                    class="input"
                                    style="width:100%; padding:6px 8px; background:var(--bg2); border:1px solid var(--border); border-radius:6px; color:var(--text); font-size:12px; outline:none;"
                                    on:change=move |e| {
                                        let val = event_target_value(&e);
                                        settings.update(|s| s.command_target_os = val);
                                        save_settings();
                                    }
                                >
                                    <option value="auto" selected=move || settings.get().command_target_os == "auto">"Auto (Detect)"</option>
                                    <option value="unix" selected=move || settings.get().command_target_os == "unix">"Unix / Linux / macOS"</option>
                                    <option value="windows" selected=move || settings.get().command_target_os == "windows">"Windows"</option>
                                </select>
                            </div>

                            <div style="display:flex; flex-direction:column; gap:4px">
                                <label style="font-size:12px; font-weight:600; color:var(--text)">"Target Shell"</label>
                                <select
                                    class="input"
                                    style="width:100%; padding:6px 8px; background:var(--bg2); border:1px solid var(--border); border-radius:6px; color:var(--text); font-size:12px; outline:none;"
                                    on:change=move |e| {
                                        let val = event_target_value(&e);
                                        settings.update(|s| s.command_shell = val);
                                        save_settings();
                                    }
                                >
                                    <option value="auto" selected=move || settings.get().command_shell == "auto">"Auto"</option>
                                    <option value="bash" selected=move || settings.get().command_shell == "bash">"bash"</option>
                                    <option value="zsh" selected=move || settings.get().command_shell == "zsh">"zsh"</option>
                                    <option value="sh" selected=move || settings.get().command_shell == "sh">"sh"</option>
                                    <option value="cmd" selected=move || settings.get().command_shell == "cmd">"cmd (cmd.exe)"</option>
                                    <option value="powershell" selected=move || settings.get().command_shell == "powershell">"powershell (pwsh)"</option>
                                </select>
                            </div>

                            <div style="display:flex; align-items:center; justify-content:space-between; padding-top:4px">
                                <div>
                                    <div style="font-size:12px; font-weight:600; color:var(--text)">"Allow Unsafe Commands"</div>
                                    <div style="font-size:10px; color:var(--text2)">"Enable destructive actions (e.g. rm -rf)"</div>
                                </div>
                                <label class="toggle">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || settings.get().command_allow_unsafe
                                        on:change=move |e| {
                                            settings.update(|s| s.command_allow_unsafe = event_target_checked(&e));
                                            save_settings();
                                        }
                                    />
                                    <span class="toggle-slider"></span>
                                </label>
                            </div>
                        </div>
                    </div>
                }.into_any()
            } else {
                view! {
                    // Panel Header
                    <div class="sidebar-header" style="display:flex; align-items:center; justify-content:space-between; padding:10px 14px; border-bottom:1px solid var(--border)">
                        <div style="display:flex; align-items:center; gap:8px; font-weight:600; color:var(--text)">
                            <LucideIcon name="sparkles" size="18" class="text-accent" />
                            <span>"CodeDroid Agent"</span>
                        </div>
                        <div style="display:flex; gap:6px; align-items:center;">
                            <button class="btn-icon-sm" title="Clear Chat History" on:click=move |_| on_clear()>
                                <LucideIcon name="plus" size="14" />
                            </button>
                            <button class="btn-icon-sm" title="Agent Configuration" on:click=move |_| show_settings.set(true)>
                                <LucideIcon name="settings" size="14" />
                            </button>
                            <button class="btn-icon-sm" title="Close Panel" on:click=move |_| close_sidebar.run(())>
                                <LucideIcon name="x" size="14" />
                            </button>
                        </div>
                    </div>

                    // Main scrollable content (Chat Log + Proposed Diffs)
                    <div class="sidebar-content" style="flex:1; overflow-y:auto; padding:12px; display:flex; flex-direction:column; gap:12px">
                        // Chat History
                        <div style="display:flex; flex-direction:column; gap:10px">
                            {move || {
                                let history = chat_history.get();
                                if history.is_empty() {
                                    view! {
                                        <div style="text-align:center; color:var(--text2); padding:48px 20px; font-size:13px; display:flex; flex-direction:column; align-items:center; justify-content:center; min-height: 250px;">
                                            <span style="color:var(--accent); margin-bottom:16px; opacity:0.8; display:inline-block"><LucideIcon name="sparkles" size="32" /></span>
                                            <p style="font-weight:600; margin:0 0 6px 0; color:var(--text); font-size:15px">"CodeDroid AI Agent"</p>
                                            <span style="font-size:12px; line-height:1.5; color:var(--text2)">"I can help you build, test, and refactor code autonomously using project tools."</span>
                                            <div style="margin-top:20px; text-align:left; background:var(--bg2); border:1px solid var(--border); border-radius:6px; padding:10px; font-size:11px; width:100%; display:flex; flex-direction:column; gap:4px">
                                                <span style="font-weight:700; color:var(--accent2)">"Try asking:"</span>
                                                <span>"• 'Find all tests in the project'"</span>
                                                <span>"• 'Implement a login form'"</span>
                                                <span>"• 'Refactor error handling in mod.rs'"</span>
                                            </div>
                                        </div>
                                    }.into_any()
                                } else {
                                    history.into_iter().map(|msg| {
                                        match msg.role.as_str() {
                                            "user" => view! {
                                                <div class="agent-card-user">
                                                    <div style="display:flex; align-items:center; justify-content:space-between; margin-bottom:4px;">
                                                        <span style="font-size:11px; font-weight:700; color:var(--accent2); display:flex; align-items:center; gap:6px;">
                                                            "You"
                                                        </span>
                                                    </div>
                                                    <div style="font-size:13px; color:var(--text); line-height:1.5; white-space:pre-wrap; word-break:break-word;">
                                                        {msg.content}
                                                    </div>
                                                </div>
                                            }.into_any(),
                                            "assistant" => view! {
                                                <div class="agent-card-assistant">
                                                    <div style="display:flex; align-items:center; justify-content:space-between; margin-bottom:6px;">
                                                        <span style="font-size:11px; font-weight:700; color:var(--accent); display:flex; align-items:center; gap:6px;">
                                                            <LucideIcon name="sparkles" size="12" />
                                                            "CodeDroid"
                                                        </span>
                                                    </div>
                                                    <div style="display:flex; flex-direction:column; gap:4px;">
                                                        {render_assistant_content(msg.content)}
                                                    </div>
                                                </div>
                                            }.into_any(),
                                            _ => {
                                                let (label, icon_name, color) = format_system_message(&msg.content);
                                                view! {
                                                    <details style="margin: 6px 0; border: 1px solid var(--border); border-radius: 6px; background: var(--bg2); overflow: hidden;">
                                                        <summary style="display: flex; align-items: center; justify-content: space-between; padding: 6px 10px; font-size: 11px; color: var(--text2); cursor: pointer; user-select: none; font-weight: 500; outline: none; list-style: none;">
                                                            <div style="display: flex; align-items: center; gap: 8px;">
                                                                <span class="details-arrow" style="transition: transform 0.2s ease-in-out; display: inline-block; font-size: 8px;">"▶"</span>
                                                                <span style=format!("color:{}", color)><LucideIcon name=icon_name size="12" /></span>
                                                                <span>{label}</span>
                                                            </div>
                                                            <span style="font-size: 10px; opacity: 0.5;">"Details"</span>
                                                        </summary>
                                                        <div style="padding: 8px 10px; border-top: 1px solid var(--border); background: var(--bg); font-family: var(--font-mono); font-size: 11px; color: var(--text2); overflow-x: auto; max-height: 200px; overflow-y: auto; white-space: pre-wrap; word-break: break-all;">
                                                            {msg.content}
                                                        </div>
                                                    </details>
                                                }.into_any()
                                            }
                                        }
                                    }).collect_view().into_any()
                                }
                            }}
                        </div>

                        // Proposed Changes Section
                        {move || {
                            let list = proposed_changes.get();
                            if list.is_empty() {
                                view! {}.into_any()
                            } else {
                                view! {
                                    <div style="margin-top:16px; border:1px solid var(--accent); border-radius:8px; background:rgba(34, 141, 242, 0.03); padding:12px; display:flex; flex-direction:column; gap:10px">
                                        <div style="display:flex; justify-content:space-between; align-items:center;">
                                            <span style="font-size:12px; font-weight:700; color:var(--text); display:flex; align-items:center; gap:6px">
                                                <LucideIcon name="edit" size="14" class="text-accent" />
                                                "Proposed Diffs"
                                                <span style="background:var(--accent); color:#fff; border-radius:10px; padding:1px 6px; font-size:10px; font-weight:800">{list.len()}</span>
                                            </span>
                                            <div style="display:flex; gap:6px">
                                                <button class="btn" style="font-size:11px; padding:4px 8px; border-radius:4px; background:var(--accent); color:#fff; border:none;"
                                                    on:click=move |_| {
                                                        let current = proposed_changes.get_untracked();
                                                        for (path, content) in current {
                                                            accept_change.with_value(|cb| cb(path.clone(), content));
                                                        }
                                                    }>
                                                    "Accept All"
                                                </button>
                                                <button class="btn" style="font-size:11px; padding:4px 8px; border-radius:4px; border:1px solid var(--border); background:transparent; color:var(--text);"
                                                    on:click=move |_| {
                                                        let current = proposed_changes.get_untracked();
                                                        for (path, _) in current {
                                                            reject_change.with_value(|cb| cb(path.clone()));
                                                        }
                                                    }>
                                                    "Reject All"
                                                </button>
                                            </div>
                                        </div>

                                        <div style="display:flex; flex-direction:column; gap:6px">
                                            {list.into_iter().map(|(path, content)| {
                                                let path_label = path.clone();
                                                let path_icon = path.clone();
                                                let path_accept = path.clone();
                                                let path_reject = path.clone();
                                                let content_clone = content.clone();
                                                let accept_cb = accept_change;
                                                let reject_cb = reject_change;
                                                let open_diff = open_file.clone();

                                                view! {
                                                    <div style="display:flex; align-items:center; justify-content:space-between; background:var(--bg2); border:1px solid var(--border); border-radius:6px; padding:6px 10px; gap:8px">
                                                        <div style="display:flex; align-items:center; gap:6px; cursor:pointer; overflow:hidden; flex:1"
                                                            on:click=move |_| open_diff.run(format!("agent-diff://{}", path_label))>
                                                            <span style="opacity:0.8">{file_icon(&path_icon)}</span>
                                                            <span style="font-size:12px; color:var(--text); text-overflow:ellipsis; overflow:hidden; white-space:nowrap; font-weight:500">{path.clone()}</span>
                                                        </div>
                                                        <div style="display:flex; gap:4px">
                                                            <button class="btn-icon-sm" style="color:var(--green); border-color:var(--border)" title="Accept"
                                                                on:click=move |_| accept_cb.with_value(|cb| cb(path_accept.clone(), content_clone.clone()))>
                                                                <LucideIcon name="check" size="12" />
                                                             </button>
                                                             <button class="btn-icon-sm" style="color:var(--red); border-color:var(--border)" title="Reject"
                                                                on:click=move |_| reject_cb.with_value(|cb| cb(path_reject.clone()))>
                                                                 <LucideIcon name="x" size="12" />
                                                             </button>
                                                        </div>
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </div>
                                    </div>
                                }.into_any()
                            }
                        }}
                    </div>

                    // Bottom Input Section
                    <div style="padding:10px; border-top:1px solid var(--border); background:var(--bg-sidebar); display:flex; flex-direction:column; gap:8px">
                        // Running Terminal Command Status Block
                        {move || {
                            if let (Some(pid), cmd_str) = (running_cmd_pid.get(), running_cmd_str.get()) {
                                view! {
                                    <div style="padding: 6px 10px; background: #1a1a1a; border: 1px solid var(--border); border-radius: 6px; display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-bottom: 4px;">
                                        <div style="display: flex; align-items: center; gap: 6px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; flex: 1;">
                                            <span class="loader-spinner" style="width:10px; height:10px; border:2px solid var(--accent); border-top-color:transparent; border-radius:50%; display:inline-block; animation:agent-spin 1s linear infinite"></span>
                                            <span style="font-family: var(--font-mono); font-size: 11px; color: var(--text); overflow: hidden; text-overflow: ellipsis;">
                                                {format!("Terminal (PID {}): {}", pid, cmd_str)}
                                            </span>
                                        </div>
                                        <button
                                            style="background: none; border: 1px solid var(--red); color: var(--red); padding: 2px 6px; border-radius: 4px; font-size: 10px; font-weight: 600; cursor: pointer; display: flex; align-items: center; gap: 4px;"
                                            on:click=move |_| {
                                                spawn_local(async move {
                                                    let _ = api::stop_process(Some(pid), false).await;
                                                });
                                                running_cmd_pid.set(None);
                                                running_cmd_str.set(String::new());
                                            }
                                        >
                                            <LucideIcon name="square" size="10" />
                                            <span>"Stop CMD"</span>
                                        </button>
                                    </div>
                                }.into_any()
                            } else {
                                view! {}.into_any()
                            }
                        }}

                        // Agent State Indicator
                        {move || {
                            let status = agent_status.get();
                            if status.is_empty() {
                                view! {}.into_any()
                            } else {
                                view! {
                                    <div style="display:flex; align-items:center; justify-content:space-between; width:100%; font-size:11px; color:var(--accent); font-weight:600; padding: 2px 4px;">
                                        <div style="display:flex; align-items:center; gap:6px">
                                            <span class="loader-spinner" style="width:12px; height:12px; border:2px solid var(--accent); border-top-color:transparent; border-radius:50%; display:inline-block; animation:agent-spin 1s linear infinite"></span>
                                            <span>{status}</span>
                                        </div>
                                        <button
                                            style="background:none; border:none; color:var(--red); cursor:pointer; font-size:10px; font-weight:700; display:flex; align-items:center; gap:4px; padding:2px 6px; border-radius:4px"
                                            on:click=move |_| {
                                                abort_requested.set(true);
                                                if let Some(pid) = running_cmd_pid.get() {
                                                    spawn_local(async move {
                                                        let _ = api::stop_process(Some(pid), false).await;
                                                    });
                                                }
                                            }
                                        >
                                            <LucideIcon name="square" size="10" />
                                            <span>"Stop"</span>
                                        </button>
                                    </div>
                                }.into_any()
                            }
                        }}

                        <div style="border: 1px solid var(--border); border-radius: 8px; background: var(--bg2); padding: 8px; display: flex; flex-direction: column; gap: 6px; box-shadow: var(--shadow-sm); transition: border-color 0.15s ease-in-out;"
                             on:focusin=move |_| {} // We can do active border color changes via CSS
                        >
                             <textarea
                                class="input"
                                style="width: 100%; min-height: 50px; max-height: 150px; font-size: 13px; padding: 4px; resize: none; background: transparent; border: none; color: var(--text); outline: none; box-shadow: none;"
                                placeholder="Ask CodeDroid to edit code..."
                                prop:value=move || input_value.get()
                                on:input=move |e| input_value.set(event_target_value(&e))
                                on:keydown=move |e| {
                                    let key = e.key();
                                    if key == "Enter" && !e.shift_key() {
                                        e.prevent_default();
                                        if agent_status.get_untracked().is_empty() {
                                            on_send.run(());
                                        }
                                    }
                                }
                            />
                            <div style="display: flex; justify-content: space-between; align-items: center; border-top: 1px solid rgba(255,255,255,0.05); padding-top: 6px; margin-top: 2px;">
                                <div style="display: flex; align-items: center; gap: 6px;">
                                    <span style="font-size: 11px; color: var(--text2); background: var(--bg); border: 1px solid var(--border); padding: 2px 8px; border-radius: 4px; display: inline-flex; align-items: center; gap: 4px;">
                                        <LucideIcon name="globe" size="10" />
                                        {move || {
                                            let s = settings.get();
                                            if s.ai_model.len() > 18 {
                                                format!("{}...", &s.ai_model[..15])
                                            } else {
                                                s.ai_model.clone()
                                            }
                                        }}
                                    </span>
                                    {move || {
                                        let s = settings.get();
                                        let mut modes = Vec::new();
                                        if s.agent_caveman { modes.push("Caveman"); }
                                        if s.agent_ponytail { modes.push("Ponytail"); }
                                        if modes.is_empty() {
                                            view! {}.into_any()
                                        } else {
                                            view! {
                                                <span style="font-size: 10px; color: var(--accent); background: rgba(34, 141, 242, 0.1); padding: 2px 6px; border-radius: 4px; font-weight: 500">
                                                    {modes.join(" + ")}
                                                </span>
                                            }.into_any()
                                        }
                                    }}
                                </div>
                                <div style="display: flex; gap: 6px;">
                                    {move || {
                                        let status = agent_status.get();
                                        if status.is_empty() {
                                            view! {
                                                <button
                                                    class="btn"
                                                    style="padding: 4px 10px; background: var(--accent); color: #fff; font-weight: 600; border-radius: 4px; border: none; cursor: pointer; height: 26px; display: flex; align-items: center; justify-content: center; box-shadow: none;"
                                                    on:click=move |_| on_send.run(())
                                                >
                                                    <LucideIcon name="arrow-up" size="14" />
                                                </button>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <button
                                                    class="btn"
                                                    style="padding: 4px 10px; background: var(--red); color: #fff; font-weight: 600; border-radius: 4px; border: none; cursor: pointer; height: 26px; display: flex; align-items: center; justify-content: center; box-shadow: none;"
                                                    on:click=move |_| {
                                                        abort_requested.set(true);
                                                        if let Some(pid) = running_cmd_pid.get() {
                                                            spawn_local(async move {
                                                                let _ = api::stop_process(Some(pid), false).await;
                                                            });
                                                        }
                                                    }
                                                >
                                                    <LucideIcon name="square" size="12" />
                                                </button>
                                            }.into_any()
                                        }
                                    }}
                                </div>
                            </div>
                        </div>
                    </div>
                }.into_any()
            }}
        </div>
    }
}
