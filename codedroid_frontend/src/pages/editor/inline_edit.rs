use crate::components::icon::LucideIcon;
use crate::pages::editor::agent_panel::llm::{call_llm, ChatMessage};
use crate::models::Settings;
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

pub fn strip_inline_markdown(content: &str) -> String {
    let mut content = content.trim().to_string();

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

    content
}

#[component]
pub fn InlineEditOverlay(
    settings: RwSignal<Settings>,
    code: RwSignal<String>,
    dirty: RwSignal<bool>,
    active_tab: RwSignal<Option<String>>,
    project_path: StoredValue<String>,
    cursor_coords: RwSignal<(f64, f64)>,
    show_snack: Callback<String>,
    save_current: Callback<bool>,
    show_inline_edit: RwSignal<bool>,
    textarea_ref: NodeRef<leptos::html::Textarea>,
) -> impl IntoView {
    let prompt = RwSignal::new(String::new());
    let loading = RwSignal::new(false);
    let backup_code = RwSignal::new(Option::<String>::None);
    let selection_range = RwSignal::new(Option::<(u32, u32)>::None);
    let show_diff_banner = RwSignal::new(false);
    
    let input_ref = NodeRef::<leptos::html::Input>::new();

    // Focus input when opened
    Effect::new(move |_| {
        if show_inline_edit.get() && !show_diff_banner.get() {
            if let Some(input) = input_ref.get() {
                let _ = input.focus();
            }
        }
    });

    // Handle Ctrl+K initialization
    let initialize_inline_edit = move || {
        if let Some(target) = textarea_ref.get() {
            use wasm_bindgen::JsCast;
            let target_el = target.unchecked_into::<web_sys::HtmlTextAreaElement>();
            let start = target_el.selection_start().unwrap().unwrap_or(0);
            let end = target_el.selection_end().unwrap().unwrap_or(0);
            selection_range.set(Some((start, end)));
        }
        prompt.set(String::new());
        loading.set(false);
        show_diff_banner.set(false);
        backup_code.set(None);
    };

    Effect::new(move |_| {
        if show_inline_edit.get() && backup_code.get_untracked().is_none() {
            initialize_inline_edit();
        }
    });

    let on_submit = {
        let project_path = project_path.clone();
        let show_snack = show_snack.clone();
        move || {
            let user_prompt = prompt.get_untracked();
            if user_prompt.trim().is_empty() || loading.get_untracked() {
                return;
            }

            loading.set(true);
            let full_code = code.get_untracked();
            let range = selection_range.get_untracked().unwrap_or((0, 0));
            let file_path = active_tab.get_untracked().unwrap_or_default();

            let selected_code = if range.0 < range.1 {
                full_code[range.0 as usize..range.1 as usize].to_string()
            } else {
                full_code.clone()
            };

            let project_path_str = project_path.get_value();
            let active_settings = settings.get_untracked();

            spawn_local(async move {
                let sys_prompt = r#"You are an expert AI programmer. The user wants you to edit a section of code inline.
Rules:
1. Return ONLY the edited replacement code.
2. DO NOT include any comments, explanations, markdown formatting (like ```), or wrap it in any blocks. Just return the raw code that should directly replace the selected text.
3. Keep the original indentation and style where appropriate."#;

                let user_msg = format!(
                    "File path: {}\nSelected Code:\n---\n{}\n---\n\nInstruction: {}",
                    file_path, selected_code, user_prompt
                );

                let messages = vec![
                    ChatMessage {
                        role: "system".to_string(),
                        content: sys_prompt.to_string(),
                    },
                    ChatMessage {
                        role: "user".to_string(),
                        content: user_msg,
                    }
                ];

                match call_llm(&project_path_str, &active_settings, messages).await {
                    Ok(resp) => {
                        let cleaned = strip_inline_markdown(&resp);
                        
                        // Backup original code
                        backup_code.set(Some(full_code.clone()));

                        // Apply the inline change
                        let mut new_code = full_code;
                        if range.0 < range.1 {
                            new_code.replace_range((range.0 as usize)..(range.1 as usize), &cleaned);
                        } else {
                            new_code = cleaned;
                        }

                        code.set(new_code);
                        dirty.set(true);
                        loading.set(false);
                        show_diff_banner.set(true);
                        
                        show_snack.run("Generated inline code. Review changes!".to_string());
                    }
                    Err(e) => {
                        loading.set(false);
                        show_snack.run(format!("Inline edit error: {}", e));
                    }
                }
            });
        }
    };

    let on_accept = {
        let show_snack = show_snack.clone();
        let save_current = save_current.clone();
        move || {
            show_inline_edit.set(false);
            show_diff_banner.set(false);
            backup_code.set(None);
            save_current.run(true);
            show_snack.run("Inline edit accepted!".to_string());
        }
    };

    let on_reject = {
        let show_snack = show_snack.clone();
        move || {
            if let Some(bc) = backup_code.get_untracked() {
                code.set(bc);
            }
            show_inline_edit.set(false);
            show_diff_banner.set(false);
            backup_code.set(None);
            show_snack.run("Inline edit rejected!".to_string());
        }
    };

    view! {
        {move || show_inline_edit.get().then(|| {
            let coords = cursor_coords.get();
            let is_loading = loading.get();
            let is_diff = show_diff_banner.get();

            view! {
                <div
                    class="inline-edit-box"
                    style=format!(
                        "position: absolute; left: {}px; top: {}px; z-index: 1050; background: var(--bg-sidebar); border: 1px solid var(--border); border-radius: 8px; box-shadow: 0 4px 20px rgba(0,0,0,0.6); padding: 8px; width: 380px; display: flex; flex-direction: column; gap: 8px; font-family: var(--font-ui)",
                        coords.0.min(800.0), // prevent going too far off screen
                        coords.1 + 24.0
                    )
                    on:keydown=move |e: web_sys::KeyboardEvent| {
                        if e.key() == "Escape" {
                            e.prevent_default();
                            if is_diff {
                                on_reject();
                            } else {
                                show_inline_edit.set(false);
                            }
                        }
                    }
                >
                    {if is_diff {
                        view! {
                            <div style="display:flex; align-items:center; justify-content:space-between; width:100%; font-size:12px; color:var(--text)">
                                <div style="display:flex; align-items:center; gap:6px; font-weight:600">
                                    <LucideIcon name="git-diff" size="14" class="text-accent" />
                                    <span>"Accept or reject AI changes?"</span>
                                </div>
                                <div style="display:flex; gap:6px">
                                    <button
                                        class="btn btn-secondary"
                                        style="font-size:11px; padding:4px 10px; border-radius:4px"
                                        on:click=move |_| on_accept()
                                    >
                                        "Accept"
                                    </button>
                                    <button
                                        class="btn"
                                        style="font-size:11px; padding:4px 10px; border-radius:4px; border:1px solid var(--border)"
                                        on:click=move |_| on_reject()
                                    >
                                        "Reject"
                                    </button>
                                </div>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <div style="display:flex; gap:6px; align-items:center; width:100%">
                                <LucideIcon name="sparkles" size="16" class="text-accent" />
                                <input
                                    node_ref=input_ref
                                    class="input"
                                    style="flex:1; font-size:13px; padding:6px 10px; border-radius:4px; border:1px solid var(--border); background:var(--bg); color:var(--text)"
                                    placeholder="Instruct AI to edit selected code..."
                                    prop:disabled=is_loading
                                    prop:value=prompt.get()
                                    on:input=move |e| prompt.set(event_target_value(&e))
                                    on:keydown=move |e: web_sys::KeyboardEvent| {
                                        if e.key() == "Enter" {
                                            e.prevent_default();
                                            on_submit();
                                        }
                                    }
                                />
                                {if is_loading {
                                    view! {
                                        <div class="loader-spinner" style="width:14px; height:14px; border:2px solid var(--accent); border-top-color:transparent; border-radius:50%; animation:agent-spin 1s linear infinite"></div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <button
                                            class="btn"
                                            style="padding:6px 10px; background: linear-gradient(135deg, var(--accent) 0%, #a855f7 100%); color:#fff; font-weight:600; border-radius:4px; border:none; cursor:pointer"
                                            on:click=move |_| on_submit()
                                        >
                                            <LucideIcon name="arrow-right" size="14" />
                                        </button>
                                    }.into_any()
                                }}
                            </div>
                        }.into_any()
                    }}
                </div>
            }
        })}
    }
}
