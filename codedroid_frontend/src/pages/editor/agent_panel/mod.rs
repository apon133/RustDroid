use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;
use gloo_storage::Storage;
use crate::api;
use crate::components::icon::LucideIcon;
use crate::pages::editor::utils::file_icon;
use crate::store;

pub mod llm;
pub mod tool_call;
pub mod diff;
pub mod read_file;
pub mod propose_diff;
pub mod write_file;
pub mod scan_project;
pub mod run_command;
pub mod delete_file;
pub mod search_grep;
pub mod list_dir;
pub mod get_definition;

pub use llm::{call_llm, ChatMessage};
pub use tool_call::{parse_tool_call, ToolCall};
pub use diff::{apply_search_replace, generate_line_diff};

const SYSTEM_PROMPT: &str = r#"You are Antigravity, a highly capable autonomous AI coding agent with 20 years of experience.
You can read files, write files, delete files, scan the project directory, run terminal commands, grep search patterns, list directories, look up symbol definitions, and propose code changes.
Use your tools to fulfill the user's objective.

To interact with the project, you must use one of the following tools by outputting the specific XML-like tags. Do not explain the tool call. Call only one tool at a time, then stop and wait for the system to execute the tool and return the output.

Available Tools:

1. Read a File (with optional line ranges to save tokens):
<read_file path="relative/path/to/file" start_line="10" end_line="50" />
Or read the entire file using:
<read_file>relative/path/to/file</read_file>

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
- To overwrite/write the entire file, you can output the entire file content without the SEARCH/REPLACE markers, but SEARCH/REPLACE is highly preferred for modifications of existing files.

3. Write/Create a New File:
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
"#;

#[component]
pub fn AgentPanel(
    project_path: String,
    project_id: String,
    open_file: Callback<String>,
    show_snack: Callback<String>,
    close_sidebar: Callback<()>,
    refresh_files: Callback<()>,
) -> impl IntoView {
    let chat_history = RwSignal::new(Vec::<ChatMessage>::new());
    let input_value = RwSignal::new(String::new());
    let agent_status = RwSignal::new(String::new());
    let proposed_changes = RwSignal::new(Vec::<(String, String)>::new());
    let abort_requested = RwSignal::new(false);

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

    // Load initial proposed changes from storage index if any
    Effect::new({
        let project_id = project_id.clone();
        move || {
            let key = format!("agent-proposed-list:{}", project_id);
            if let Ok(list) = gloo_storage::LocalStorage::get::<Vec<(String, String)>>(&key) {
                proposed_changes.set(list);
            }
        }
    });

    // Save proposed changes list to storage whenever it changes
    Effect::new({
        let project_id = project_id.clone();
        move || {
            let key = format!("agent-proposed-list:{}", project_id);
            let val = proposed_changes.get();
            let _ = gloo_storage::LocalStorage::set(&key, &val);
        }
    });

    let accept_change = {
        let resolved_path = resolved_path.clone();
        let project_id = project_id.clone();
        let open_file = open_file.clone();
        let show_snack = show_snack.clone();
        let refresh_files = refresh_files.clone();
        move |path: String, content: String| {
            let full_path = format!("{}/{}", resolved_path.get_untracked(), path);
            let path_clone = path.clone();
            let content_clone = content.clone();
            let open_file = open_file.clone();
            let show_snack = show_snack.clone();
            let project_id = project_id.clone();
            let refresh_files = refresh_files.clone();
            spawn_local(async move {
                match api::save_file_api(&full_path, &content_clone).await {
                    Ok(_) => {
                        // Update local storage editor cache for relative and absolute path
                        let rel_key = store::file_key(&project_id, &path_clone);
                        store::save_file(&rel_key, &content_clone);

                        let abs_key = store::file_key(&project_id, &full_path);
                        store::save_file(&abs_key, &content_clone);

                        // Clean up LocalStorage diff
                        let diff_key = format!("agent-diff:{}:{}", project_id, path_clone);
                        let _ = gloo_storage::LocalStorage::delete(&diff_key);

                        // Remove from proposed changes
                        proposed_changes.update(|list| {
                            list.retain(|(p, _)| p != &path_clone);
                        });

                        // Trigger file list refresh
                        refresh_files.run(());

                        show_snack.run(format!("Saved and applied changes to {}", path_clone));
                        
                        // Open the relative path in the editor
                        open_file.run(path_clone);
                    }
                    Err(e) => {
                        show_snack.run(format!("Failed to apply changes: {}", e));
                    }
                }
            });
        }
    };

    let reject_change = {
        let project_id = project_id.clone();
        let show_snack = show_snack.clone();
        move |path: String| {
            let diff_key = format!("agent-diff:{}:{}", project_id, path);
            let _ = gloo_storage::LocalStorage::delete(&diff_key);

            proposed_changes.update(|list| {
                list.retain(|(p, _)| p != &path);
            });

            show_snack.run(format!("Rejected changes for {}", path));
        }
    };

    // Inline action handlers are used below to avoid FnOnce constraint issues

    let run_agent_loop = {
        let resolved_path = resolved_path.clone();
        let project_id = project_id.clone();
        let open_file = open_file.clone();
        let show_snack = show_snack.clone();
        let refresh_files = refresh_files.clone();
        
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

            spawn_local(async move {
                abort_requested.set(false);
                agent_status.set("Thinking...".to_string());
                
                let resolved_path_str = resolved_path.get_untracked();
                let mut loop_count = 0;
                const MAX_LOOPS: usize = 10;

                while loop_count < MAX_LOOPS {
                    loop_count += 1;
                    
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
                        system_prompt.push_str("- Pattern: `[thing] [action] [reason]. [next step].`\n");
                    }
                    
                    if settings.agent_ponytail {
                        system_prompt.push_str("\n\n=== PERSONA: PONYTAIL MODE ===\n");
                        system_prompt.push_str("- Enforce lazy senior developer mode. Lazy means efficient, not careless. The best code is the code never written.\n");
                        system_prompt.push_str("- Stop at the first rung that holds: YAGNI, reuse existing helper/util, use stdlib/native platform features, use already-installed dependencies, or make it one line.\n");
                        system_prompt.push_str("- Refuse abstractions not requested. No boilerplate. Deletion over addition. Boring over clever. Fewest files possible. Shortest working diff wins.\n");
                        system_prompt.push_str("- Fix root causes, not symptoms. Grep callers and fix once at the shared function.\n");
                        system_prompt.push_str("- Mark intentional simplifications with a `ponytail:` comment naming the ceiling and upgrade path.\n");
                    }

                    system_prompt.push_str("\n\n=== WORKSPACE CONTEXT ===");
                    system_prompt.push_str(&format!("\nProject Root: {}", resolved_path_str));
                    system_prompt.push_str("\n=========================");

                    let mut api_messages = vec![
                        ChatMessage {
                            role: "system".to_string(),
                            content: system_prompt,
                        }
                    ];
                    api_messages.extend(history.clone());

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
                            if let Some(tool) = parse_tool_call(&ai_response) {
                                match tool {
                                    ToolCall::ReadFile { path, start_line, end_line } => {
                                         if let (Some(s), Some(e)) = (start_line, end_line) {
                                             agent_status.set(format!("Reading file: {} (lines {}-{})...", path, s, e));
                                         } else {
                                             agent_status.set(format!("Reading file: {}...", path));
                                         }
                                         let result_msg = read_file::execute(&resolved_path_str, &path, start_line, end_line).await;
                                         if abort_requested.get() {
                                             history.push(ChatMessage {
                                                 role: "system".to_string(),
                                                 content: "Agent execution stopped by user.".to_string(),
                                             });
                                             chat_history.set(history.clone());
                                             break;
                                         }
                                         history.push(ChatMessage {
                                             role: "system".to_string(),
                                             content: result_msg,
                                         });
                                         chat_history.set(history.clone());
                                     }
                                     ToolCall::ProposeDiff { path, new_content: edit_block } => {
                                         agent_status.set(format!("Proposing diff: {}...", path));
                                         let full_path = format!("{}/{}", resolved_path_str, path);
                                         
                                         // Read existing content to build line diff
                                         let current_content = match api::read_file_api(&full_path).await {
                                             Ok(resp) if resp.error.is_empty() => resp.content,
                                             _ => String::new(),
                                         };

                                         match apply_search_replace(&current_content, &edit_block) {
                                             Ok(new_content) => {
                                                 let diff = generate_line_diff(&current_content, &new_content);
                                                 
                                                 // Store diff in LocalStorage
                                                 let diff_key = format!("agent-diff:{}:{}", project_id, path);
                                                 let _ = gloo_storage::LocalStorage::set(&diff_key, &diff);

                                                 // Update proposed changes list
                                                 proposed_changes.update(|list| {
                                                     list.retain(|(p, _)| p != &path);
                                                     list.push((path.clone(), new_content.clone()));
                                                 });

                                                 show_snack.run(format!("Diff proposed for {}!", path));
                                                 
                                                 // Open virtual diff view
                                                 open_file.run(format!("agent-diff://{}", path));

                                                 history.push(ChatMessage {
                                                     role: "system".to_string(),
                                                     content: format!("Successfully proposed diff for {}. Waiting for user's approval (Accept/Reject).", path),
                                                 });
                                                 chat_history.set(history.clone());
                                                 break; // Pause loop to wait for user accept/reject
                                             }
                                             Err(err_msg) => {
                                                 history.push(ChatMessage {
                                                     role: "system".to_string(),
                                                     content: format!("Error applying search/replace block: {}", err_msg),
                                                 });
                                                 chat_history.set(history.clone());
                                             }
                                         }
                                     }
                                     ToolCall::WriteFile { path, content } => {
                                         agent_status.set(format!("Writing file: {}...", path));
                                         let result_msg = write_file::execute(&resolved_path_str, &path, &content).await;
                                         if abort_requested.get() {
                                             history.push(ChatMessage {
                                                 role: "system".to_string(),
                                                 content: "Agent execution stopped by user.".to_string(),
                                             });
                                             chat_history.set(history.clone());
                                             break;
                                         }
                                         if result_msg.starts_with("File written successfully") {
                                             // Sync editor cache
                                             let rel_key = store::file_key(&project_id, &path);
                                             store::save_file(&rel_key, &content);

                                             let full_path = format!("{}/{}", resolved_path_str, path);
                                             let abs_key = store::file_key(&project_id, &full_path);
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
                                         let result_msg = scan_project::execute(&resolved_path_str).await;
                                         if abort_requested.get() {
                                             history.push(ChatMessage {
                                                 role: "system".to_string(),
                                                 content: "Agent execution stopped by user.".to_string(),
                                             });
                                             chat_history.set(history.clone());
                                             break;
                                         }
                                         history.push(ChatMessage {
                                             role: "system".to_string(),
                                             content: result_msg,
                                         });
                                         chat_history.set(history.clone());
                                     }
                                     ToolCall::RunCommand { command } => {
                                         agent_status.set(format!("Running command: {}...", command));
                                         let result_msg = run_command::execute(&resolved_path_str, &command).await;
                                         if abort_requested.get() {
                                             history.push(ChatMessage {
                                                 role: "system".to_string(),
                                                 content: "Agent execution stopped by user.".to_string(),
                                             });
                                             chat_history.set(history.clone());
                                             break;
                                         }
                                         history.push(ChatMessage {
                                             role: "system".to_string(),
                                             content: result_msg,
                                         });
                                         chat_history.set(history.clone());
                                     }
                                     ToolCall::DeleteFile { path } => {
                                         agent_status.set(format!("Deleting file: {}...", path));
                                         let result_msg = delete_file::execute(&resolved_path_str, &path).await;
                                         if abort_requested.get() {
                                             history.push(ChatMessage {
                                                 role: "system".to_string(),
                                                 content: "Agent execution stopped by user.".to_string(),
                                             });
                                             chat_history.set(history.clone());
                                             break;
                                         }
                                         if result_msg.contains("deleted successfully") {
                                             // Clean up editor cache
                                             let rel_key = store::file_key(&project_id, &path);
                                             let _ = gloo_storage::LocalStorage::delete(&rel_key);

                                             let full_path = format!("{}/{}", resolved_path_str, path);
                                             let abs_key = store::file_key(&project_id, &full_path);
                                             let _ = gloo_storage::LocalStorage::delete(&abs_key);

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
                                         agent_status.set(format!("Searching query: {}...", query));
                                         let result_msg = search_grep::execute(&resolved_path_str, &query).await;
                                         if abort_requested.get() {
                                             history.push(ChatMessage {
                                                 role: "system".to_string(),
                                                 content: "Agent execution stopped by user.".to_string(),
                                             });
                                             chat_history.set(history.clone());
                                             break;
                                         }
                                         history.push(ChatMessage {
                                             role: "system".to_string(),
                                             content: result_msg,
                                         });
                                         chat_history.set(history.clone());
                                     }
                                     ToolCall::ListDir { path } => {
                                         agent_status.set(format!("Listing directory: {}...", path));
                                         let result_msg = list_dir::execute(&resolved_path_str, &path).await;
                                         if abort_requested.get() {
                                             history.push(ChatMessage {
                                                 role: "system".to_string(),
                                                 content: "Agent execution stopped by user.".to_string(),
                                             });
                                             chat_history.set(history.clone());
                                             break;
                                         }
                                         history.push(ChatMessage {
                                             role: "system".to_string(),
                                             content: result_msg,
                                         });
                                         chat_history.set(history.clone());
                                     }
                                     ToolCall::GetDefinition { path, line, character } => {
                                         agent_status.set(format!("Looking up definition at {}:{}:{}...", path, line, character));
                                         let result_msg = get_definition::execute(&resolved_path_str, &path, line, character).await;
                                         if abort_requested.get() {
                                             history.push(ChatMessage {
                                                 role: "system".to_string(),
                                                 content: "Agent execution stopped by user.".to_string(),
                                             });
                                             chat_history.set(history.clone());
                                             break;
                                         }
                                         history.push(ChatMessage {
                                             role: "system".to_string(),
                                             content: result_msg,
                                         });
                                         chat_history.set(history.clone());
                                     }
                                }
                            } else {
                                // No tool calls found - execution loop finished
                                break;
                            }
                        }
                        Err(e) => {
                            history.push(ChatMessage {
                                role: "system".to_string(),
                                content: format!("Error invoking AI: {}", e),
                            });
                            chat_history.set(history);
                            break;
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
                }"
            </style>
            // Panel Header
            <div class="sidebar-header" style="display:flex; align-items:center; justify-content:space-between; padding:10px 14px; border-bottom:1px solid var(--border)">
                <div style="display:flex; align-items:center; gap:8px; font-weight:600; color:var(--text)">
                    <LucideIcon name="sparkles" size="18" class="text-accent" />
                    <span>"Antigravity AI"</span>
                </div>
                <div style="display:flex; gap:6px">
                    <button class="btn btn-icon" title="Clear History" on:click=move |_| on_clear()>
                        <LucideIcon name="trash" size="16" />
                    </button>
                    <button class="btn btn-icon" title="Close Panel" on:click=move |_| close_sidebar.run(())>
                        <LucideIcon name="x" size="16" />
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
                                <div style="text-align:center; color:var(--text2); padding:24px 10px; font-size:13px">
                                    <span style="color:var(--accent); margin-bottom:8px; opacity:0.6; display:inline-block"><LucideIcon name="sparkles" size="32" /></span>
                                    <p style="font-weight:500; margin-bottom:4px">"Ask Antigravity anything!"</p>
                                    <span style="font-size:11px">"e.g., 'Find all tests in the project', 'Implement a login form', or 'Add a delete button to explorer'."</span>
                                </div>
                            }.into_any()
                        } else {
                            history.into_iter().map(|msg| {
                                let (bubble_class, bubble_style, label) = match msg.role.as_str() {
                                    "user" => (
                                        "chat-bubble user",
                                        "align-self: flex-end; background: linear-gradient(135deg, var(--accent) 0%, #a855f7 100%); color:#fff; border-radius: 12px 12px 2px 12px; max-width:85%; padding:8px 12px; font-size:13px; word-break:break-word; margin-left:auto;",
                                        "You"
                                    ),
                                    "assistant" => (
                                        "chat-bubble assistant",
                                        "align-self: flex-start; background: var(--bg-active); border: 1px solid var(--border); color:var(--text); border-radius: 12px 12px 12px 2px; max-width:85%; padding:8px 12px; font-size:13px; word-break:break-word;",
                                        "Antigravity"
                                    ),
                                    _ => (
                                        "chat-bubble system",
                                        "align-self: center; background: rgba(255,255,255,0.03); border: 1px dashed var(--border); color:var(--text2); border-radius: 6px; width:100%; padding:6px 10px; font-size:11px; font-family: monospace; white-space: pre-wrap; word-break:break-all;",
                                        "System"
                                    )
                                };
                                view! {
                                    <div style="display:flex; flex-direction:column; gap:4px">
                                        <span style=move || if msg.role == "user" { "font-size:10px; color:var(--text2); font-weight:600; text-align:right" } else { "font-size:10px; color:var(--text2); font-weight:600; text-align:left" }>{label}</span>
                                        <div class=bubble_class style=bubble_style>
                                            {msg.content}
                                        </div>
                                    </div>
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
                            <div style="margin-top:16px; border-top:1px solid var(--border); padding-top:16px">
                                <div style="display:flex; justify-content:space-between; align-items:center; margin-bottom:8px">
                                    <span style="font-size:12px; font-weight:700; color:var(--text); display:flex; align-items:center; gap:6px">
                                        <LucideIcon name="edit" size="14" class="text-accent" />
                                        "Proposed Diffs"
                                        <span style="background:var(--accent); color:#000; border-radius:10px; padding:1px 6px; font-size:10px; font-weight:800">{list.len()}</span>
                                    </span>
                                    <div style="display:flex; gap:6px">
                                        <button class="btn btn-secondary" style="font-size:10px; padding:3px 8px; border-radius:4px" 
                                            on:click={
                                                let accept_change = accept_change.clone();
                                                move |_| {
                                                    let current = proposed_changes.get_untracked();
                                                    for (path, content) in current {
                                                        accept_change(path.clone(), content);
                                                    }
                                                }
                                            }>
                                            "Accept All"
                                        </button>
                                        <button class="btn" style="font-size:10px; padding:3px 8px; border-radius:4px; border:1px solid var(--border)" 
                                            on:click={
                                                let reject_change = reject_change.clone();
                                                move |_| {
                                                    let current = proposed_changes.get_untracked();
                                                    for (path, _) in current {
                                                        reject_change(path.clone());
                                                    }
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
                                        let accept_cb = accept_change.clone();
                                        let reject_cb = reject_change.clone();
                                        let open_diff = open_file.clone();
                                        
                                        view! {
                                            <div style="display:flex; align-items:center; justify-content:space-between; background:var(--bg-active); border:1px solid var(--border); border-radius:6px; padding:6px 10px; gap:8px">
                                                <div style="display:flex; align-items:center; gap:6px; cursor:pointer; overflow:hidden; flex:1"
                                                    on:click=move |_| open_diff.run(format!("agent-diff://{}", path_label))>
                                                    <span style="opacity:0.8">{file_icon(&path_icon)}</span>
                                                    <span style="font-size:12px; color:var(--text); text-overflow:ellipsis; overflow:hidden; white-space:nowrap; font-weight:500">{path.clone()}</span>
                                                </div>
                                                <div style="display:flex; gap:4px">
                                                    <button class="btn btn-icon" style="color:#10b981" title="Accept"
                                                        on:click=move |_| accept_cb(path_accept.clone(), content_clone.clone())>
                                                        <LucideIcon name="check" size="14" />
                                                    </button>
                                                    <button class="btn btn-icon" style="color:#ef4444" title="Reject"
                                                        on:click=move |_| reject_cb(path_reject.clone())>
                                                        <LucideIcon name="x" size="14" />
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
                
                // Agent State Indicator
                {move || {
                    let status = agent_status.get();
                    if status.is_empty() {
                        view! {}.into_any()
                    } else {
                        view! {
                            <div style="display:flex; align-items:center; justify-content:space-between; width:100%; font-size:11px; color:var(--accent); font-weight:600">
                                <div style="display:flex; align-items:center; gap:6px">
                                    <span class="loader-spinner" style="width:12px; height:12px; border:2px solid var(--accent); border-top-color:transparent; border-radius:50%; display:inline-block; animation:agent-spin 1s linear infinite"></span>
                                    <span>{status}</span>
                                </div>
                                <button
                                    style="background:none; border:none; color:var(--error, #ef4444); cursor:pointer; font-size:10px; font-weight:700; display:flex; align-items:center; gap:4px; padding:2px 6px; border-radius:4px"
                                    on:click=move |_| abort_requested.set(true)
                                >
                                    <LucideIcon name="square" size="10" />
                                    <span>"Stop"</span>
                                </button>
                            </div>
                        }.into_any()
                    }
                }}

                <div style="display:flex; gap:6px; align-items:flex-end">
                    <textarea
                        class="input"
                        style="flex:1; min-height:40px; max-height:120px; font-size:13px; padding:8px; resize:none; border-radius:6px; background:var(--bg); color:var(--text); border:1px solid var(--border)"
                        placeholder="Ask Antigravity to edit code..."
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
                    {move || {
                        let status = agent_status.get();
                        if status.is_empty() {
                            view! {
                                <button
                                    class="btn"
                                    style="padding:10px 14px; background: linear-gradient(135deg, var(--accent) 0%, #a855f7 100%); color:#fff; font-weight:600; border-radius:6px; border:none; cursor:pointer; height:40px; display:flex; align-items:center; justify-content:center"
                                    on:click=move |_| on_send.run(())
                                >
                                    <LucideIcon name="arrow-up" size="18" />
                                </button>
                            }.into_any()
                        } else {
                            view! {
                                <button
                                    class="btn"
                                    style="padding:10px 14px; background: var(--error, #ef4444); color:#fff; font-weight:600; border-radius:6px; border:none; cursor:pointer; height:40px; display:flex; align-items:center; justify-content:center"
                                    on:click=move |_| abort_requested.set(true)
                                    title="Stop Execution"
                                >
                                    <LucideIcon name="square" size="18" />
                                </button>
                            }.into_any()
                        }
                    }}
                </div>
            </div>
        </div>
    }
}
